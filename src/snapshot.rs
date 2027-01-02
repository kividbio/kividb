use crate::cpus::ScopeExt as _;
use crate::list_values::ListValues;
use crate::store;
use crate::store::Key;
use crate::store::ValueRef;
use crate::types::SharedBytes;
use crate::types::{
    ConsumerGroup, KiviDBValue, Pel, SortedSetInner, StreamId, StreamInner, TsInner,
};
use crate::types::{VSetEntry, VectorSetInner};
use crate::vector::{DistanceMetric, FieldType, IndexOn, IndexSchema, SchemaField, VectorAlgo};
use crate::write_lock;
use ahash::AHashMap;
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::sync::Arc;

pub mod blocks;
mod large_collection;
pub(crate) mod lzf;
pub mod on_disk;
mod rdb_812;
#[cfg(target_os = "linux")]
pub(crate) use rdb_812::machine_memory;
#[cfg(test)]
pub(crate) use rdb_812::with_expansion_limit;
mod rdb_dialect;
pub use rdb_dialect::is_rdb_header;
mod rdb_extensions;
pub use rdb_extensions::is_unrepresentable;

/// Returned by `load_snapshot` — key-value data plus any index schemas that
/// were embedded in the snapshot file.
pub struct LoadedSnapshot {
    pub dbs: Vec<HashMap<Key, KiviDBValue>>,
    /// Index schemas serialised by the previous run. May be empty when loading
    /// an older snapshot that predates index persistence.
    pub index_schemas: Vec<IndexSchema>,
    /// The dictionaries (`FT.DICTADD`): name, terms.
    pub dictionaries: Vec<(String, Vec<String>)>,
    /// HNSW graphs saved in the snapshot (indexed by "index_name" →
    /// field_name → Arc<HnswIndex>). When present for a given field, backfill
    /// is skipped and the saved graph is used directly, preserving precision.
    pub hnsw_graphs: std::collections::HashMap<
        String,
        std::collections::HashMap<String, std::sync::Arc<crate::vector::HnswIndex>>,
    >,
    /// Key expiries, one map per database: key → absolute Unix milliseconds.
    /// Keys whose expiry had already passed at load time are dropped from
    /// `dbs` instead of appearing here. Empty maps for an image written before
    /// expiries were persisted.
    pub expiries: Vec<HashMap<Key, u64>>,
    /// The function libraries, as a `FUNCTION DUMP` payload: `None` for an
    /// image that holds none, or one written before they were kept. Loaded
    /// with [`restore_functions`].
    pub functions: Option<Vec<u8>>,
    /// The order of each index's documents: the index, and its documents'
    /// keys, first written first. Empty for an image written before it was
    /// kept. Given to the indexes with `vector::restore_document_orders`.
    pub document_orders: Vec<(String, crate::vector::postings::KeyList)>,
    /// What the image says of its time series links: whether its compaction
    /// rules are kept as 1.1 kept them, on their source alone. Given to
    /// [`note_image_links`] or [`note_dataset_links`] by whoever puts the
    /// dataset in place, once the image is read whole.
    pub ts_links: TsLinks,
    /// The keys of each database kept out of eviction (`BLESS`), as the
    /// image marks them ([`TAG_BLESSED`]). Given to the store with
    /// [`restore_blessed_into_store`] once its keys are in it.
    pub blessed: BlessedKeys,
}

/// What a dataset's time series links are (see [`KDB_TS_LINKS_MAGIC`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TsLinks {
    /// As written: no compaction rule, a series that names its source, or
    /// the links section.
    #[default]
    AsWritten,
    /// Rules kept as 1.1 kept them: rules, no series that names its source,
    /// and no links section; or the undecided section, written by a node
    /// that held such rules. Linked by the node once it is a master
    /// ([`link_compactions`]).
    Undecided,
}

/// Set while the dataset holds compaction rules as 1.1 kept them that this
/// node has not linked: from a load of such an image (at startup, or a full
/// sync) until the node links them as a master, or a full sync of an image
/// whose links are as written takes the dataset's place. While set, every
/// image with rules is written with the undecided section
/// ([`KDB_TS_UNDECIDED_MAGIC`]), and none with the links section, so that a
/// later start links what this node did not.
static LINKS_UNDECIDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the dataset holds compaction rules not yet linked (see
/// [`LINKS_UNDECIDED`]).
pub fn links_undecided() -> bool {
    LINKS_UNDECIDED.load(std::sync::atomic::Ordering::Acquire)
}

/// Counts the whole datasets the node has had ([`note_dataset_links`]): a
/// thread that read the compaction rules of one, and holds writes later,
/// compares it to see whether another took that one's place meanwhile.
static DATASETS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A whole dataset, whose links are `links`, is now the node's: as startup
/// begins to load one (with [`TsLinks::AsWritten`]), when a log it replays
/// flushes everything before it, and after a full sync's swap.
pub fn note_dataset_links(links: TsLinks) {
    LINKS_UNDECIDED.store(
        links == TsLinks::Undecided,
        std::sync::atomic::Ordering::Release,
    );
    DATASETS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// Which whole dataset the node has (see [`DATASETS`]): read before its
/// compaction rules are, and again with writes held.
pub fn dataset_number() -> u64 {
    DATASETS.load(std::sync::atomic::Ordering::SeqCst)
}

/// An image whose links are `links` was read whole and added to the dataset
/// startup loads (`dump.kdb`, an AOF base, a `preload-file`): with rules kept
/// as 1.1 kept them, the dataset holds some.
pub fn note_image_links(links: TsLinks) {
    if links == TsLinks::Undecided {
        LINKS_UNDECIDED.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// Per-database key expiries as absolute Unix milliseconds.
pub type ExpiryMaps = Vec<HashMap<Key, u64>>;

/// Magic opening the key-expiry section of a KDB image.
const KDB_EXPIRY_MAGIC: &[u8; 8] = b"KIVIEX1\0";
const KDB_INDEX_MAGIC: &[u8; 8] = b"KIVIDX1\0";
const KDB_HNSW_MAGIC: &[u8; 8] = b"KIVIHN1\0";
/// Index aliases. Written last, after the expiry section: a build that does
/// not know this section stops scanning when it meets it, and must already
/// have read everything it does know.
const KDB_ALIAS_MAGIC: &[u8; 8] = b"KIVIAL1\0";
/// What an index's schema says beyond field names and types: `AS` names,
/// `SORTABLE`, `SEPARATOR`, `WEIGHT`, … and the index's `STOPWORDS`. After
/// the alias section, for the same reason that one is after the expiries.
const KDB_FIELD_OPTIONS_MAGIC: &[u8; 8] = b"KIVIFO1\0";
/// Synonym groups of each index, and the dictionaries. After the field
/// options: an older release stops reading at a section it does not know.
const KDB_SYNONYMS_MAGIC: &[u8; 8] = b"KIVISD1\0";
/// The element type of each vector field that is not FLOAT32. Last, for the
/// same reason as the synonyms: the schema section has no room for it, and
/// an older release that stops before it reads the field as FLOAT32.
const KDB_VECTOR_TYPES_MAGIC: &[u8; 8] = b"KIVIVT1\0";
/// The function libraries, as a `FUNCTION DUMP` payload. Last, after the
/// vector types: an older release reads everything else and stops here, as
/// it did before libraries were kept.
const KDB_FUNCTIONS_MAGIC: &[u8; 8] = b"KIVIFN1\0";
/// The language of each index that is not English or that reads it from a
/// field (`LANGUAGE`, `LANGUAGE_FIELD`). After the function libraries: an
/// older release reads everything else, and stops here.
const KDB_LANGUAGE_MAGIC: &[u8; 8] = b"KIVILG1\0";
/// `SCORE` and `SCORE_FIELD` of each index that sets either otherwise than
/// the default. Last, for the same reason as the language.
const KDB_SCORE_MAGIC: &[u8; 8] = b"KIVISR1\0";
/// The indexes made with `NOFREQS`: a count, then each one's name. Last, for
/// the same reason as the score: an older release reads everything else, and
/// stops here.
const KDB_NOFREQS_MAGIC: &[u8; 8] = b"KIVINF1\0";
/// The `FILTER` expression of each index that has one: a count, then each
/// index's name and filter expression string.
const KDB_FILTER_MAGIC: &[u8; 8] = b"KIVIFL1\0";
/// The order of each index's documents, which `SORTBY` gives documents it
/// finds level in, and a query without it (see `vector::postings`): a count,
/// then each index's name, a count, and its documents' keys, first written
/// first. Last, for the same reason as `NOFREQS`: an older release reads
/// everything else, and stops here.
const KDB_ORDER_MAGIC: &[u8; 8] = b"KIVIDO1\0";
/// A section with nothing after its magic, which says that the image's time
/// series links are as written. 1.1 kept a compaction's rule on its source
/// alone, and a master that loads an image without a series that names its
/// source links its compactions (see [`TsLinks`]). Written, last, only for
/// an image that has rules and no series naming its source, all of its rules
/// dead (#593), which a master would otherwise link on its next start; and
/// not while the node holds rules it has not linked ([`links_undecided`]).
/// An older release reads everything else, and stops here.
const KDB_TS_LINKS_MAGIC: &[u8; 8] = b"KIVITL1\0";
/// A section with nothing after its magic, which says that the image's time
/// series hold compaction rules as 1.1 kept them that the node did not link
/// ([`links_undecided`]): a master that loads it links them, whatever else
/// the image holds, as a series some rule made at runtime names its source.
/// Written, last, only while the node holds rules it has not linked, by
/// every writer of a whole image. An older release reads everything else,
/// and stops here.
const KDB_TS_UNDECIDED_MAGIC: &[u8; 8] = b"KIVITU1\0";

// Field-type tags used inside the index schema section.
const SCHEMA_FIELD_TEXT: u8 = 0;
const SCHEMA_FIELD_TAG: u8 = 1;
const SCHEMA_FIELD_NUMERIC: u8 = 2;
const SCHEMA_FIELD_VECTOR: u8 = 3;
/// A GEO field (#1004). Every reader before it takes a type byte it does not
/// know for TEXT, so the field-options section also carries
/// [`GEO_FIELD_MARKER`] for each GEO field: an option those readers do not
/// know, which makes them refuse the image rather than load the field as
/// TEXT.
const SCHEMA_FIELD_GEO: u8 = 4;
/// A GEOSHAPE field (#1096). As for GEO, the field-options section also
/// carries [`GEOSHAPE_FIELD_MARKER`] for it, followed by its coordinate
/// system (`FLAT` or `SPHERICAL`): a reader that does not know the type
/// takes the byte for TEXT and refuses the image at that option.
const SCHEMA_FIELD_GEOSHAPE: u8 = 5;
/// The option word that marks a GEOSHAPE field (see [`SCHEMA_FIELD_GEOSHAPE`]).
const GEOSHAPE_FIELD_MARKER: &str = "GEOSHAPE";
/// The first option word, after `AS name`, of a GEO field in the
/// field-options section (see [`SCHEMA_FIELD_GEO`]).
const GEO_FIELD_MARKER: &str = "GEO";

const VECTOR_ALGO_FLAT: u8 = 0;
const VECTOR_ALGO_HNSW: u8 = 1;

const TAG_STRING: u8 = 1;
const TAG_LIST: u8 = 2;
const TAG_HASH: u8 = 3;
const TAG_SET: u8 = 4;
const TAG_SORTEDSET: u8 = 5;

/// What a sorted set with a NaN score is refused with, in Redis's words.
const NAN_SCORE: &str = "Zset with NAN score detected";

/// A sorted-set score read from a snapshot, a `DUMP` payload or a Redis
/// RDB file, unless it is NaN. Redis refuses one there, and so does this:
/// no command makes one (`ZADD` and `ZINCRBY` refuse it), the order of the
/// set would put it above `+inf`, and the score ranges take there to be
/// none, as in `ZCOUNT -inf +inf` being `ZCARD` (#414). An infinite score
/// is a score.
fn zset_score(score: f64) -> Option<f64> {
    (!score.is_nan()).then_some(score)
}

/// [`zset_score`] for a reader that reports why.
fn zset_score_or_error(score: f64) -> io::Result<f64> {
    zset_score(score).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, NAN_SCORE))
}
const TAG_STREAM: u8 = 6;
const TAG_JSON: u8 = 7;
const TAG_TIMESERIES: u8 = 8;
const TAG_VECTORSET: u8 = 9;
const TAG_HASH_EX: u8 = 10;
const TAG_ARRAY: u8 = 11;
/// Stream entries + last_id, plus max_deleted_id, entries_added, max_entries,
/// and consumer groups (PEL + consumers). `TAG_STREAM` remains readable for
/// dumps written before groups were persisted.
const TAG_STREAM_V2: u8 = 12;
/// `TAG_STREAM_V2` followed by the stream's idempotent-production state.
/// Written only for streams that have any, so a dump that never used
/// `XADD … IDMP` or `XCFGSET` stays readable by older builds.
const TAG_STREAM_V3: u8 = 13;
/// `TAG_TIMESERIES` followed by the series' duplicate policy and compaction
/// rules. Written only for a series that has a non-default policy or any
/// rules, so dumps without them stay readable by older builds.
const TAG_TIMESERIES_V2: u8 = 14;
/// `TAG_TIMESERIES_V2` followed by the series it is a compaction of. Written
/// only for a compaction, so other series stay readable by older builds.
const TAG_TIMESERIES_V3: u8 = 15;
/// New tag so older builds reject quantized sets instead of misreading them.
const TAG_VECTORSET_V2: u8 = 16;
/// `TAG_TIMESERIES_V2` followed by whether the series is a compaction of
/// another (a byte, 0 or 1), that series if it is, then its `IGNORE`
/// settings: the time difference (u64) and the value difference (f64 bits).
/// Written only when either setting is not 0, so other series stay readable
/// by 1.2, which refuses this one ("unknown type tag 17").
const TAG_TIMESERIES_V4: u8 = 17;
/// A set some of whose members have a deadline (Redis 8.12's set member
/// expiration): `TAG_SET`'s members, then a count and each member with a
/// deadline, the member's bytes and the deadline (Unix ms). Written only for
/// such a set, so other sets stay readable by older builds, which refuse
/// this one ("unknown type tag 18").
const TAG_SET_EX: u8 = 18;
/// Not a type: written between a key and its type tag for a key kept out of
/// eviction (`BLESS SET key NO-EVICT`). Written only for such a key, so
/// other keys stay readable by older builds, which refuse this one
/// ("unknown type tag 19") rather than load it as a key that can be
/// evicted.
const TAG_BLESSED: u8 = 19;

/// Per-database keys kept out of eviction (`BLESS`), as an image or a Redis
/// RDB file marks them.
pub type BlessedKeys = Vec<Vec<Key>>;

/// Whether `byte` is a value's type tag: what follows the empty key as 1.2.0
/// wrote it ([`read_image`]). 1.2.0's tags only: no later one follows it.
fn is_tag(byte: u8) -> bool {
    (TAG_STRING..=TAG_TIMESERIES_V3).contains(&byte)
}

/// What every section after the databases opens with.
const SECTION_MAGIC_PREFIX: &[u8; 4] = b"KIVI";

/// Fill `buf`; `Ok(false)` if the image ends before its first byte and
/// nothing of the block it is part of was read before it (`started`). An
/// image that ends inside the block is torn.
fn fill_or_end(r: &mut impl Read, buf: &mut [u8], started: bool) -> io::Result<bool> {
    let mut at = 0;
    while at < buf.len() {
        match r.read(&mut buf[at..]) {
            Ok(0) if at == 0 && !started => return Ok(false),
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "the snapshot ends inside a section's magic: it is cut short",
                ));
            }
            Ok(n) => at += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// `result`, the reading of the `section` section's body, with an image that
/// ends inside it said to be cut short (#474).
///
/// Reaching the end of the image partway through a section is never a clean
/// end, on any reading: a section is either all there or the image is torn.
/// The error stays [`io::ErrorKind::UnexpectedEof`], a fault of the layout,
/// so that [`read_retrying`] still reads a 1.2.0 image again as it says.
fn whole_section<T>(section: &str, result: io::Result<T>) -> io::Result<T> {
    result.map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("the snapshot ends inside its {section} section: it is cut short"),
            )
        } else {
            e
        }
    })
}

/// [`whole_section`] for the index, HNSW graph and alias sections, with one
/// that is all there but cannot be used refused as well, saying which.
///
/// They were read best-effort, and one that could not be used ended the scan
/// with a warning. The images of 1.0 to 1.2.0 hold the key expiries and the
/// function libraries after them, so every TTL and library was dropped with
/// it, and the indexes were not rebuilt either. No writer makes such a
/// section, so refusing one refuses no image KiviDB wrote whole (#474).
fn usable_section<T>(section: &str, result: io::Result<T>) -> io::Result<T> {
    whole_section(section, result).map_err(|e| {
        if e.kind() == io::ErrorKind::InvalidData {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the snapshot's {section} section cannot be used: {e}"),
            )
        } else {
            e
        }
    })
}

/// A snapshot file that goes to the disk as it is written, a few megabytes
/// at a time, rather than all at once when it is synced.
///
/// Written into the page cache at memory speed and synced at the end, a
/// gigabyte of snapshot was a gigabyte queued at the disk at once. On a slow
/// disk that is seconds, and everything else waited behind it: the AOF's
/// once-a-second sync, and the file system's journal, which every append to
/// the AOF needs whenever it updates the file's size or time. A connection
/// appending its records waited out the snapshot in `write`, and its reply
/// with it, and so did every reply waiting for the AOF behind it — 2 to 3
/// seconds at a time on a 150 MB/s disk, more on a slower or busier one
/// (#243). Here each [`PACE_BYTES`] written is handed to the disk, and the
/// piece before it waited for: never more than two pieces queued, so the AOF
/// and the journal get their turns while a snapshot is written, and the
/// snapshot's pages leave the page cache once they are on the disk. A fast
/// disk writes a piece in a few milliseconds, and the snapshot takes about as
/// long as before.
pub(crate) struct PacedFile {
    file: File,
    /// Bytes written so far.
    written: u64,
    /// Up to here, handed to the disk.
    started: u64,
    /// Up to here, on the disk.
    done: u64,
}

/// How much of a snapshot is written before it is handed to the disk.
const PACE_BYTES: u64 = 8 << 20;

impl PacedFile {
    pub(crate) fn new(file: File) -> Self {
        PacedFile {
            file,
            written: 0,
            started: 0,
            done: 0,
        }
    }

    pub(crate) fn sync_all(&self) -> io::Result<()> {
        self.file.sync_all()
    }

    /// Hand what was written since the last call to the disk, and wait for
    /// what was handed to it before. Best effort: whatever this does not do,
    /// the final `sync_all` does, and reports.
    fn pace(&mut self) {
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            let fd = self.file.as_raw_fd();
            // SAFETY: plain system calls on a descriptor this owns; they
            // touch no memory of ours.
            unsafe {
                libc::sync_file_range(
                    fd,
                    self.started as libc::off64_t,
                    (self.written - self.started) as libc::off64_t,
                    libc::SYNC_FILE_RANGE_WRITE,
                );
                if self.started > self.done {
                    let len = (self.started - self.done) as libc::off64_t;
                    let waited = libc::sync_file_range(
                        fd,
                        self.done as libc::off64_t,
                        len,
                        libc::SYNC_FILE_RANGE_WAIT_BEFORE
                            | libc::SYNC_FILE_RANGE_WRITE
                            | libc::SYNC_FILE_RANGE_WAIT_AFTER,
                    );
                    if waited == 0 {
                        libc::posix_fadvise(
                            fd,
                            self.done as libc::off_t,
                            len as libc::off_t,
                            libc::POSIX_FADV_DONTNEED,
                        );
                    }
                }
            }
        }
        self.done = self.started;
        self.started = self.written;
    }
}

impl Write for PacedFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.file.write(buf)?;
        self.written += n as u64;
        if self.written - self.started >= PACE_BYTES {
            self.pace();
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn write_bytes(w: &mut impl Write, data: &[u8]) -> io::Result<()> {
    w.write_all(&(data.len() as u32).to_le_bytes())?;
    w.write_all(data)
}

/// A set with member TTLs, as a KDB entry and a `DUMP` payload hold it,
/// tag first: a plain set's ([`TAG_SET`]) when no member has a deadline,
/// which every build reads; else [`TAG_SET_EX`].
fn write_set_ex(w: &mut impl Write, inner: &crate::types::SetInner) -> io::Result<()> {
    let plain = inner.expiries.is_empty();
    w.write_all(&[if plain { TAG_SET } else { TAG_SET_EX }])?;
    w.write_all(&(inner.members.len() as u32).to_le_bytes())?;
    let mut written = Ok(());
    inner.members.for_each(|member| {
        if written.is_ok() {
            written = write_bytes(w, member);
        }
    });
    written?;
    if plain {
        return Ok(());
    }
    // In the order of the members, not of the deadlines' own table, which
    // differs from process to process: the same set is the same bytes
    // (`MIGRATE` compares `DUMP` payloads).
    let mut count = 0u32;
    inner.members.for_each(|member| {
        count += u32::from(inner.deadline(member).is_some());
    });
    w.write_all(&count.to_le_bytes())?;
    let mut written = Ok(());
    inner.members.for_each(|member| {
        if let (Ok(()), Some(at)) = (&written, inner.deadline(member)) {
            written = write_bytes(w, member).and_then(|()| w.write_all(&at.to_le_bytes()));
        }
    });
    written
}

/// A [`TAG_SET_EX`] value, after its tag. A member whose deadline has passed
/// is dropped, unless `keep_past`: then it is kept with its deadline, for
/// the `SREM` that says it went (under an AOF or a replica's load, where
/// fields are held, and in a `RESTORE` payload, which every reader of the
/// stream restores alike). A deadline of a member the set does not have, or
/// a second one of a member, is refused: no writer makes one.
fn read_set_ex(r: &mut impl Read, keep_past: bool) -> io::Result<crate::types::SetInner> {
    let count = read_u32_le(r)? as usize;
    let mut members = crate::member_set::MemberSet::with_capacity(hint(count));
    for _ in 0..count {
        members.insert_loaded(&read_bytes(r)?)?;
    }
    let timed = read_u32_le(r)? as usize;
    let mut expiries = crate::types::Expiries::with_capacity(hint(timed));
    let now = crate::types::field_now();
    for _ in 0..timed {
        let member = read_bytes(r)?;
        let at = read_u64_le(r)?;
        if !members.contains(&member) || expiries.contains_key(&member[..]) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a set member deadline without its member",
            ));
        }
        if keep_past || !crate::types::field_due(at, now) {
            expiries.insert(&member[..], at);
        } else {
            members.remove(&member);
        }
    }
    Ok(crate::types::SetInner { members, expiries })
}

/// A hash's field count, then each field's saved name and its value, in
/// [`crate::types::HashFields::iter`]'s order: what a KDB entry and a
/// `DUMP` payload of a hash hold. One walk of the hash, which reads no
/// field's TTL ([`crate::types::HashFields::for_each`]).
fn write_hash_fields(w: &mut impl Write, fields: &crate::types::HashFields) -> io::Result<()> {
    w.write_all(&(fields.len() as u32).to_le_bytes())?;
    let mut written = Ok(());
    fields.for_each(|field, value| {
        if written.is_ok() {
            written = write_bytes(w, &crate::hash_fields::saved_name(field))
                .and_then(|()| write_bytes(w, &value));
        }
    });
    written
}

/// A sorted set in score order, with the exact bits of each score.
fn write_sorted_set(w: &mut impl Write, set: &SortedSetInner) -> io::Result<()> {
    w.write_all(&(set.len() as u32).to_le_bytes())?;
    for (member, score) in set.iter() {
        write_scored_member(w, &member, score)?;
    }
    Ok(())
}

#[inline]
fn write_scored_member(w: &mut impl Write, member: &[u8], score: f64) -> io::Result<()> {
    write_bytes(w, member)?;
    w.write_all(&score.to_bits().to_le_bytes())
}

/// `buf` is reused across vectors to avoid one allocation per vector.
fn write_f32s(w: &mut impl Write, v: &[f32], buf: &mut Vec<u8>) -> io::Result<()> {
    buf.clear();
    buf.extend(v.iter().flat_map(|f| f.to_le_bytes()));
    w.write_all(buf)
}

/// Floats or ids written as a snapshot holds them, little-endian, in one
/// write: on a little-endian machine straight from where they are, else
/// through `buf`.
fn write_le<T: LeWord>(w: &mut impl Write, v: &[T], buf: &mut Vec<u8>) -> io::Result<()> {
    if cfg!(target_endian = "little") {
        // SAFETY: `T` is `f32` or `u32` (see `LeWord`): four bytes, no
        // padding, each a valid `u8`; on a little-endian machine they are
        // its `to_le_bytes`.
        let bytes = unsafe {
            std::slice::from_raw_parts(v.as_ptr().cast::<u8>(), std::mem::size_of_val(v))
        };
        w.write_all(bytes)
    } else {
        buf.clear();
        buf.extend(v.iter().flat_map(|x| x.le()));
        w.write_all(buf)
    }
}

/// The words [`write_le`] writes.
trait LeWord: Copy {
    fn le(self) -> [u8; 4];
}

impl LeWord for f32 {
    fn le(self) -> [u8; 4] {
        self.to_le_bytes()
    }
}

impl LeWord for u32 {
    fn le(self) -> [u8; 4] {
        self.to_le_bytes()
    }
}

/// Checked multiply so a corrupt length errors instead of overflowing.
fn read_items(r: &mut impl Read, count: usize, size: usize) -> io::Result<Vec<u8>> {
    let len = count.checked_mul(size).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "a vector set's vector is too long",
        )
    })?;
    read_exactly(r, len)
}

fn read_bytes(r: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    read_exactly(r, len)
}

/// What an entry's key length is written as when the key is empty (#441).
///
/// A key length of 0 ends a database's section ([`write_kdb_db_end`]), and
/// Redis allows the empty key: written with a length of 0, it ended its
/// database there, and the image could not be read past it. No key has this
/// length (keys this long cannot be written, see [`write_key`]), so it stands
/// for the empty key, with no bytes after it. A reader before 1.2.1 takes it
/// for the length of a key of 4 GiB, runs out of image before it has one,
/// and refuses the image.
const EMPTY_KEY_LEN: u32 = u32::MAX;

/// An entry's key: its length, then its bytes; the empty key as
/// [`EMPTY_KEY_LEN`] alone.
fn write_key(w: &mut impl Write, key: &[u8]) -> io::Result<()> {
    if key.is_empty() {
        return w.write_all(&EMPTY_KEY_LEN.to_le_bytes());
    }
    if key.len() >= EMPTY_KEY_LEN as usize {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a key of 4 GiB or more cannot be written to a snapshot",
        ));
    }
    write_bytes(w, key)
}

/// How much room to make ahead for `count` things an image says follow.
///
/// An image is not always this server's own: `RESTORE` takes one from a
/// client, and its checksum is no guard against one made up to lie. So a count
/// is trusted only as far as this, and a container grows past it as what it
/// holds is actually read: an image that claims four billion elements and
/// stops runs out of input long before it runs out of memory.
fn hint(count: usize) -> usize {
    count.min(1 << 16)
}

/// `len` bytes. Room for the lot is made at once only for a length that is
/// small; past that it grows with what is read (see [`hint`]).
fn read_exactly(r: &mut impl Read, len: usize) -> io::Result<Vec<u8>> {
    const AT_ONCE: usize = 1 << 20;
    if len <= AT_ONCE {
        let mut buf = vec![0u8; len];
        r.read_exact(&mut buf)?;
        return Ok(buf);
    }
    let mut buf = Vec::with_capacity(AT_ONCE);
    Read::take(&mut *r, len as u64).read_to_end(&mut buf)?;
    if buf.len() != len {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(buf)
}

fn write_stream_id(w: &mut impl Write, id: &StreamId) -> io::Result<()> {
    w.write_all(&id.ms.to_le_bytes())?;
    w.write_all(&id.seq.to_le_bytes())
}

fn read_stream_id(r: &mut impl Read) -> io::Result<StreamId> {
    let mut buf = [0u8; 16];
    r.read_exact(&mut buf)?;
    Ok(StreamId::new(
        u64::from_le_bytes(buf[..8].try_into().unwrap()),
        u64::from_le_bytes(buf[8..].try_into().unwrap()),
    ))
}

fn read_u32_le(r: &mut impl Read) -> io::Result<u32> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

fn read_u64_le(r: &mut impl Read) -> io::Result<u64> {
    let mut buf = [0u8; 8];
    r.read_exact(&mut buf)?;
    Ok(u64::from_le_bytes(buf))
}

fn write_stream_entries(w: &mut impl Write, inner: &StreamInner) -> io::Result<()> {
    w.write_all(&(inner.entries.len() as u32).to_le_bytes())?;
    for (id, entry) in inner.entries.iter() {
        write_stream_id(w, &id)?;
        w.write_all(&(entry.field_count() as u32).to_le_bytes())?;
        for (field, val) in entry.fields() {
            write_bytes(w, field)?;
            write_bytes(w, val)?;
        }
    }
    write_stream_id(w, &inner.last_id)
}

fn write_stream_groups(w: &mut impl Write, inner: &StreamInner) -> io::Result<()> {
    write_stream_id(w, &inner.max_deleted_id)?;
    w.write_all(&inner.entries_added.to_le_bytes())?;
    w.write_all(&inner.max_entries.unwrap_or(0).to_le_bytes())?;
    w.write_all(&(inner.groups.len() as u32).to_le_bytes())?;
    for (name, g) in inner.groups.iter() {
        write_bytes(w, name.as_bytes())?;
        write_stream_id(w, &g.last_id)?;
        w.write_all(&g.entries_read.to_le_bytes())?;
        w.write_all(&(g.pel.len() as u32).to_le_bytes())?;
        for (id, pel) in g.pel.iter() {
            write_stream_id(w, id)?;
            // An entry `XNACK` released is written with no name and a
            // delivery time below `NACKED_BELOW`, which a real delivery
            // never has; one that a consumer named "" owns is kept above
            // it, so that the two read back apart (#833).
            let delivered_at = match pel.consumer() {
                Some(c) if c.as_bytes().is_empty() => pel
                    .delivered_at
                    .max(crate::commands::stream_extra::NACKED_BELOW),
                // A released entry with a later time (one a Redis RDB left
                // with no consumer) is written below the mark, so that it
                // reads back released and not as the empty name's.
                None => pel
                    .delivered_at
                    .min(crate::commands::stream_extra::NACKED_BELOW - 1),
                Some(_) => pel.delivered_at,
            };
            write_bytes(w, pel.shown_consumer())?;
            w.write_all(&delivered_at.to_le_bytes())?;
            w.write_all(&pel.delivery_count.to_le_bytes())?;
        }
        w.write_all(&(g.consumers.len() as u32).to_le_bytes())?;
        for (cname, last_seen) in g.consumers.iter() {
            write_bytes(w, cname.as_bytes())?;
            w.write_all(&last_seen.to_le_bytes())?;
        }
    }
    Ok(())
}

fn write_stream_value(w: &mut impl Write, inner: &StreamInner) -> io::Result<()> {
    if inner.idmp.is_unused() {
        w.write_all(&[TAG_STREAM_V2])?;
        write_stream_entries(w, inner)?;
        return write_stream_groups(w, inner);
    }
    w.write_all(&[TAG_STREAM_V3])?;
    write_stream_entries(w, inner)?;
    write_stream_groups(w, inner)?;
    write_stream_idmp(w, inner)
}

/// A retry that arrives after a restart or a failover has to be recognised
/// just as it would have been before, so what a stream remembers about its
/// producers is part of its value. `0` stands for "not set" in the two
/// settings; their valid ranges start at 1.
fn write_stream_idmp(w: &mut impl Write, inner: &StreamInner) -> io::Result<()> {
    let idmp = &inner.idmp;
    w.write_all(&idmp.duration_secs.unwrap_or(0).to_le_bytes())?;
    w.write_all(&idmp.maxsize.unwrap_or(0).to_le_bytes())?;
    w.write_all(&idmp.iids_added.to_le_bytes())?;
    w.write_all(&idmp.iids_duplicates.to_le_bytes())?;
    w.write_all(&(idmp.producers.len() as u32).to_le_bytes())?;
    for (producer, state) in idmp.producers.iter() {
        write_bytes(w, producer)?;
        w.write_all(&(state.order.len() as u32).to_le_bytes())?;
        for record in state.order.iter() {
            write_bytes(w, &record.iid)?;
            write_stream_id(w, &record.entry_id)?;
            w.write_all(&record.added_ms.to_le_bytes())?;
        }
    }
    Ok(())
}

fn read_stream_idmp(r: &mut impl Read, stream: &mut StreamInner) -> io::Result<()> {
    let nonzero = |n: u64| if n == 0 { None } else { Some(n) };
    stream.idmp.duration_secs = nonzero(read_u64_le(r)?);
    stream.idmp.maxsize = nonzero(read_u64_le(r)?);
    stream.idmp.iids_added = read_u64_le(r)?;
    stream.idmp.iids_duplicates = read_u64_le(r)?;
    let producers = read_u32_le(r)? as usize;
    for _ in 0..producers {
        let producer: Arc<[u8]> = Arc::from(read_bytes(r)?.as_slice());
        let records = read_u32_le(r)? as usize;
        let mut state = crate::types::ProducerIdmp::default();
        for _ in 0..records {
            let iid: Arc<[u8]> = Arc::from(read_bytes(r)?.as_slice());
            let entry_id = read_stream_id(r)?;
            let added_ms = read_u64_le(r)?;
            state.by_iid.insert(Arc::clone(&iid), entry_id.clone());
            state.order.push_back(crate::types::IdmpRecord {
                iid,
                entry_id,
                added_ms,
            });
        }
        stream.idmp.producers.insert(producer, state);
    }
    Ok(())
}

fn read_stream_entries(r: &mut impl Read) -> io::Result<StreamInner> {
    let count = read_u32_le(r)? as usize;
    let mut stream = StreamInner::new();
    let mut entries = crate::types::LoadedEntries::new();
    for _ in 0..count {
        let id = read_stream_id(r)?;
        let fcount = read_u32_le(r)? as usize;
        let mut fields = Vec::with_capacity(hint(fcount));
        for _ in 0..fcount {
            let f = read_bytes(r)?;
            let v = read_bytes(r)?;
            fields.push((f, v));
        }
        if !crate::types::StreamEntries::fits(&fields) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "stream entry's field names are too large",
            ));
        }
        entries.insert(id, &fields);
    }
    stream.entries = entries.finish();
    stream.last_id = read_stream_id(r)?;
    Ok(stream)
}

fn read_stream_groups(r: &mut impl Read, stream: &mut StreamInner) -> io::Result<()> {
    stream.max_deleted_id = read_stream_id(r)?;
    stream.entries_added = read_u64_le(r)?;
    let max_entries = read_u64_le(r)?;
    stream.max_entries = if max_entries == 0 {
        None
    } else {
        Some(max_entries)
    };
    let gcount = read_u32_le(r)? as usize;
    stream.groups.reserve(hint(gcount));
    for _ in 0..gcount {
        // Group and consumer names are any bytes, as in Redis.
        let name = crate::types::StreamName::from(read_bytes(r)?);
        let last_id = read_stream_id(r)?;
        let entries_read = read_u64_le(r)?;
        let pel_count = read_u32_le(r)? as usize;
        // Inserting each entry builds the per-consumer index, which is not
        // saved.
        let mut pel = Pel::new();
        for _ in 0..pel_count {
            let id = read_stream_id(r)?;
            let consumer = read_bytes(r)?;
            let delivered_at = read_u64_le(r)?;
            let delivery_count = read_u64_le(r)?;
            // No name and a delivery time `XNACK` gives: released, as it was
            // saved (snapshots from before #833 wrote the same).
            if consumer.is_empty() && delivered_at < crate::commands::stream_extra::NACKED_BELOW {
                pel.insert_released(id, delivered_at, delivery_count);
            } else {
                pel.insert(id, &consumer, delivered_at, delivery_count);
            }
        }
        let ccount = read_u32_le(r)? as usize;
        let mut consumers = AHashMap::with_capacity(hint(ccount));
        for _ in 0..ccount {
            let cname = crate::types::StreamName::from(read_bytes(r)?);
            let last_seen = read_u64_le(r)?;
            consumers.insert(cname, last_seen);
        }
        stream.groups.insert(
            name.clone(),
            ConsumerGroup {
                name,
                last_id,
                entries_read,
                pel,
                consumers,
                active: Default::default(),
            },
        );
    }
    Ok(())
}

fn read_stream_value(r: &mut impl Read, tag: u8) -> io::Result<KiviDBValue> {
    let mut stream = read_stream_entries(r)?;
    if tag == TAG_STREAM_V2 || tag == TAG_STREAM_V3 {
        read_stream_groups(r, &mut stream)?;
    }
    if tag == TAG_STREAM_V3 {
        read_stream_idmp(r, &mut stream)?;
    }
    Ok(KiviDBValue::Stream(Arc::new(parking_lot::RwLock::new(
        stream,
    ))))
}

macro_rules! read_lock {
    ($shard:expr) => {
        $shard.read()
    };
}

/// Leading bytes of every KDB image, snapshot file or AOF preamble alike.
pub const KDB_MAGIC: &[u8; 8] = b"KIVIDB01";

// ── Streaming KDB writer ─────────────────────────────────────────────────────
//
// Split out of `write_snapshot` so the AOF rewrite can emit the same image
// without cloning the dataset into intermediate `HashMap`s first, which
// would double peak memory during a rewrite. Driving the writer shard by
// shard costs nothing extra.
//
// The pieces must be called in this order — header, then per db (entries, db
// end), then the index sections — because that is the order `load_snapshot`
// reads them in.

/// Magic plus the number of database sections that follow.
pub fn write_kdb_header(w: &mut impl Write, db_count: u32) -> io::Result<()> {
    w.write_all(KDB_MAGIC)?;
    w.write_all(&db_count.to_le_bytes())
}

/// Zero-length key: the sentinel that closes a database section.
pub fn write_kdb_db_end(w: &mut impl Write) -> io::Result<()> {
    w.write_all(&0u32.to_le_bytes())
}

/// One key/value pair — the key, a type tag, then the value's own encoding.
pub fn write_kdb_entry(
    w: &mut impl Write,
    key: &(impl AsRef<[u8]> + ?Sized),
    value: crate::store::ValueRef<'_>,
) -> io::Result<()> {
    write_key(w, key.as_ref())?;
    write_kdb_value(w, value)
}

fn write_list(out: &mut impl Write, list: &ListValues) -> io::Result<()> {
    out.write_all(&[TAG_LIST])?;
    out.write_all(&(list.len() as u32).to_le_bytes())?;
    for item in list.iter() {
        write_bytes(out, &item)?;
    }
    Ok(())
}

/// One value as an entry lays it out after its key: a type tag, then the
/// value's own encoding.
pub fn write_kdb_value(w: &mut impl Write, value: crate::store::ValueRef<'_>) -> io::Result<()> {
    match value {
        // Written from its record, by whoever can read that.
        ValueRef::OnDisk(_) => return Err(io::Error::other("the value is on disk")),

        ValueRef::String(bytes) => {
            w.write_all(&[TAG_STRING])?;
            write_bytes(w, &bytes)?;
        }

        ValueRef::List(arc) => write_list(w, &arc.read())?,

        ValueRef::Hash(arc) => {
            w.write_all(&[TAG_HASH])?;
            write_hash_fields(w, &arc.read())?;
        }

        ValueRef::Set(arc) => {
            w.write_all(&[TAG_SET])?;
            let inner = arc.read();
            w.write_all(&(inner.len() as u32).to_le_bytes())?;
            let mut written = Ok(());
            inner.for_each(|member| {
                if written.is_ok() {
                    written = write_bytes(w, member);
                }
            });
            written?;
        }

        ValueRef::SetEx(arc) => write_set_ex(w, &arc.read())?,

        ValueRef::SortedSet(arc) => {
            w.write_all(&[TAG_SORTEDSET])?;
            write_sorted_set(w, &arc.read())?;
        }

        ValueRef::Stream(arc) => {
            write_stream_value(w, &arc.read())?;
        }

        ValueRef::Json(arc) => {
            w.write_all(&[TAG_JSON])?;
            let inner = arc.read();
            // serde_json::to_vec is the fastest compact serialiser you already depend on
            let json_bytes = serde_json::to_vec(&*inner).unwrap_or_else(|_| b"null".to_vec());
            write_bytes(w, &json_bytes)?;
        }

        ValueRef::TimeSeries(arc) => {
            write_series(w, &arc.read(), &mut SeriesLinks::default())?;
        }

        ValueRef::VectorSet(arc) => {
            let inner = arc.read();
            // Any f32 set stays readable by 1.2, in a `DUMP` too; NOQUANT is
            // lost on reload, restore or migration.
            let legacy = inner.quant == crate::vector::quant::Quant::F32;
            w.write_all(&[if legacy {
                TAG_VECTORSET
            } else {
                TAG_VECTORSET_V2
            }])?;
            w.write_all(&(inner.dim as u32).to_le_bytes())?;

            // Persist metric as a single byte
            let metric_byte: u8 = match inner.metric {
                crate::vector::DistanceMetric::Cosine => 0,
                crate::vector::DistanceMetric::L2 => 1,
                crate::vector::DistanceMetric::InnerProduct => 2,
            };
            w.write_all(&[metric_byte])?;
            if !legacy {
                w.write_all(&[inner.quant.to_byte()])?;
            }

            w.write_all(&(inner.entries.len() as u32).to_le_bytes())?;

            let mut floats = Vec::new();
            let mut buf = Vec::new();
            // The vectors the set's graph holds in its place, read a chunk
            // at a time (see `vset_graph::Reader`: the set's read lock keeps
            // them as they are between chunks).
            let graph = inner.graph.get().filter(|g| g.exact());
            let mut reader = None;
            for (i, (name, entry)) in inner.entries.iter().enumerate() {
                if i % crate::vector::vset_graph::READ_CHUNK == 0 {
                    reader = None;
                }
                // Element name
                write_bytes(w, name.as_bytes())?;

                use crate::vector::quant::StoredVector;
                let decoded: StoredVector;
                let vector = match &entry.vector {
                    Some(v) => v,
                    None => {
                        let found = graph.and_then(|g| {
                            let r = reader.get_or_insert_with(|| g.reader());
                            r.encoding().decode(r.encoded(name.as_bytes())?)
                        });
                        decoded = found.ok_or_else(|| {
                            io::Error::other("a vector set element has no vector")
                        })?;
                        &decoded
                    }
                };
                match (vector, legacy) {
                    // Legacy layout keeps a per-vector length.
                    (StoredVector::F32(v), true) => {
                        w.write_all(&(v.len() as u32).to_le_bytes())?;
                        write_f32s(w, v, &mut buf)?;
                    }
                    (StoredVector::F32(v), false) => write_f32s(w, v, &mut buf)?,
                    (
                        StoredVector::Q8 {
                            norm,
                            range,
                            values,
                        },
                        false,
                    ) => {
                        w.write_all(&norm.to_le_bytes())?;
                        w.write_all(&range.to_le_bytes())?;
                        buf.clear();
                        buf.extend(values.iter().map(|&q| q as u8));
                        w.write_all(&buf)?;
                    }
                    (StoredVector::Bin { norm, bits }, false) => {
                        w.write_all(&norm.to_le_bytes())?;
                        for word in bits.iter() {
                            w.write_all(&word.to_le_bytes())?;
                        }
                    }
                    // Unreachable via commands; fall back to floats.
                    (other, true) => {
                        other.to_f32(inner.dim, &mut floats);
                        w.write_all(&(floats.len() as u32).to_le_bytes())?;
                        write_f32s(w, &floats, &mut buf)?;
                    }
                }

                // Optional attrs JSON
                match &entry.attrs {
                    Some(s) => {
                        w.write_all(&[1u8])?;
                        write_bytes(w, s.as_bytes())?;
                    }
                    None => {
                        w.write_all(&[0u8])?;
                    }
                }
            }
        }

        ValueRef::HashEx(arc) => {
            w.write_all(&[TAG_HASH_EX])?;
            let inner = arc.read();
            write_hash_fields(w, &inner.fields)?;
            // Expiries: u32 count followed by (field, unix_ms) pairs, the
            // deadlines as they are kept (#594).
            w.write_all(&(inner.expiries.len() as u32).to_le_bytes())?;
            for (field, at) in inner.expiries.iter() {
                write_bytes(w, &crate::hash_fields::saved_name(field))?;
                w.write_all(&at.to_le_bytes())?;
            }
        }

        ValueRef::Array(arc) => {
            w.write_all(&[TAG_ARRAY])?;
            let inner = arc.read();
            // Sparse: (index, value) pairs, not a dense run — an array
            // with one element at index 10^9 must not cost 10^9 slots
            // on disk.
            w.write_all(&(inner.entries.len() as u32).to_le_bytes())?;
            for (idx, val) in inner.entries.iter() {
                w.write_all(&idx.to_le_bytes())?;
                write_bytes(w, val)?;
            }
            // Cursor and ring window are part of the value's observable
            // state (ARNEXT / ARRING), so they have to survive a reload.
            // ring_size 0 encodes "not a ring" — a 0-size ring is
            // rejected at the command layer, so it's free as a sentinel.
            w.write_all(&inner.next_insert.to_le_bytes())?;
            w.write_all(&inner.ring_size.unwrap_or(0).to_le_bytes())?;
        }

        // The probabilistic types: their tag, then `sketch::write_kdb`.
        ValueRef::Sketch(arc) => {
            w.write_all(&[crate::sketch::TAG_SKETCH])?;
            crate::sketch::write_kdb(w, &arc.read())?;
        }
    }
    Ok(())
}

/// Index schema and HNSW graph sections, which close a KDB image.
///
/// Both are optional and self-announcing, so a reader that stops after the
/// database sections simply hits EOF and never sees them.
pub fn write_kdb_index_sections(
    w: &mut impl Write,
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    // ── Index schema section (optional, appended after all DB data) ───────────
    // Magic: b"KIVIDX1\0" (8 bytes) so old readers that stop after db_count
    // databases just hit EOF — they never read these bytes.
    let Some(store) = index_store else {
        return Ok(());
    };
    let guard = store.read();
    if guard.is_empty() {
        return Ok(());
    }

    // Indexes only; their aliases have a section of their own.
    let defs: Vec<&crate::vector::IndexDef> = guard
        .iter()
        .filter(|(key, def)| !crate::vector::is_alias(key, def))
        .map(|(_, def)| def)
        .collect();
    if defs.is_empty() {
        return Ok(());
    }
    w.write_all(KDB_INDEX_MAGIC)?;
    w.write_all(&(defs.len() as u32).to_le_bytes())?;
    for def in &defs {
        write_index_schema(w, def)?;
    }

    // ── HNSW graph section (appended after index schemas) ──────────
    // Magic: b"KIVIHN1\0". Old readers encounter EOF after KIVIDX1 —
    // they never reach this magic and gracefully fall back to backfill.
    let mut hnsw_indexes: Vec<(&str, &str, &crate::vector::HnswIndex)> = Vec::new();
    for def in &defs {
        for (field_name, live) in &def.indexes {
            if let crate::vector::LiveIndex::Hnsw(arc) = live {
                hnsw_indexes.push((&def.name, field_name.as_str(), arc.as_ref()));
            }
        }
    }
    if !hnsw_indexes.is_empty() {
        w.write_all(KDB_HNSW_MAGIC)?;
        w.write_all(&(hnsw_indexes.len() as u32).to_le_bytes())?;
        for (index_name, field_name, hnsw) in &hnsw_indexes {
            write_hnsw_graph(w, index_name, field_name, hnsw)?;
        }
    }
    Ok(())
}

/// Key-expiry section, which closes a KDB image.
///
/// Until this existed a KDB image carried values only. `SAVE` followed by a
/// restart, and every replica full sync, therefore turned each expiring key
/// into a permanent one: a session store reloaded with every session immortal.
///
/// Times are absolute Unix milliseconds — the same form `PEXPIREAT`
/// replicates — so they mean the same thing on whichever node loads them.
/// They are taken from the keys' own entries as the dataset is captured
/// ([`freeze`]), so an expiry cannot outlive its key into an image.
///
/// It is written *last*, after the index sections, deliberately: a build that
/// predates it reads the sections it knows and then stops, so a dump written
/// by this build still loads there (without TTLs, as before) if a release has
/// to be rolled back.
///
/// This writes it from maps already collected, as the tests make images; a
/// capture of the keyspace writes the same layout from the entries it holds
/// ([`FrozenDataset`]).
#[cfg(test)]
pub fn write_kdb_expiry_maps<K: AsRef<[u8]>>(
    w: &mut impl Write,
    per_db: &[HashMap<K, u64>],
) -> io::Result<()> {
    if per_db.iter().all(|m| m.is_empty()) {
        return Ok(());
    }
    w.write_all(KDB_EXPIRY_MAGIC)?;
    w.write_all(&(per_db.len() as u32).to_le_bytes())?;
    for map in per_db {
        w.write_all(&(map.len() as u32).to_le_bytes())?;
        for (key, at_ms) in map {
            write_bytes(w, key.as_ref())?;
            w.write_all(&at_ms.to_le_bytes())?;
        }
    }
    Ok(())
}

fn system_time_to_unix_ms(t: std::time::SystemTime) -> u64 {
    t.duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn unix_ms_now() -> u64 {
    system_time_to_unix_ms(std::time::SystemTime::now())
}

/// A complete KDB image of owned values: header, databases, index sections.
/// Values in hand have no time to live: a dataset with TTLs is written from
/// a capture of the keyspace ([`freeze_dataset`]).
pub fn write_kdb_image<K: AsRef<[u8]>>(
    w: &mut impl Write,
    maps: &[HashMap<K, KiviDBValue>],
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    write_kdb_header(w, maps.len() as u32)?;
    let mut links = SeriesLinks::for_image();
    for map in maps {
        for (k, v) in map {
            write_kdb_entry_noting(w, k, v.view(), false, &mut links)?;
        }
        write_kdb_db_end(w)?;
    }
    // Functions before the best-effort index sections (see `write_to`).
    write_kdb_functions_section(w, function_libraries().as_deref())?;
    write_kdb_index_sections(w, index_store)?;
    write_kdb_alias_section(w, index_store)?;
    write_kdb_language_section(w, index_store)?;
    write_kdb_score_section(w, index_store)?;
    write_kdb_nofreqs_section(w, index_store)?;
    write_kdb_filter_section(w, index_store)?;
    write_kdb_order_section(w, index_store)?;
    links.write_section(w)
}

/// A time series as an entry lays it out after its key: its tag, then the
/// series. What it has of its links is noted in `links`.
fn write_series(w: &mut impl Write, inner: &TsInner, links: &mut SeriesLinks) -> io::Result<()> {
    // Its links to other series, but in a `DUMP` (`dump_payload`).
    let linked = !IN_DUMP.get();
    let rules: &[crate::types::CompactionRule] = if linked { &inner.rules } else { &[] };
    let source = if linked { inner.source.as_ref() } else { None };
    links.rules |= !rules.is_empty();
    links.sources |= source.is_some();
    let has_ignore = inner.ignore_max_time_diff != 0 || inner.ignore_max_val_diff != 0.0;
    // The duplicate policy and the compaction rules were not saved at
    // all: after a restart (or on a replica, after a full sync) every
    // series was back on the default policy and no longer fed its
    // compactions — silently.
    let extended = !rules.is_empty()
        || inner.duplicate_policy != crate::types::DuplicatePolicy::Last
        || source.is_some()
        || has_ignore;
    w.write_all(&[if has_ignore {
        TAG_TIMESERIES_V4
    } else if source.is_some() {
        TAG_TIMESERIES_V3
    } else if extended {
        TAG_TIMESERIES_V2
    } else {
        TAG_TIMESERIES
    }])?;
    // What is held for the compactions alone goes where they go: not in a
    // `DUMP`, but for a slot migration, which makes them again.
    let whole = linked || WHOLE_SERIES.get();
    let (from, held) = if whole {
        (0, 0)
    } else {
        (inner.visible_from(), inner.held_back())
    };
    w.write_all(&((inner.samples.len() - held) as u32).to_le_bytes())?;
    for (ts, val) in inner.samples.range(from..) {
        w.write_all(&ts.to_le_bytes())?;
        w.write_all(&val.to_bits().to_le_bytes())?;
    }
    // Persist metadata
    w.write_all(&inner.retention.to_le_bytes())?;
    // A u64 on every target, so a 32-bit build reads a 64-bit one's
    // snapshot (and compiles: usize is 4 bytes there).
    // A chunk size is a multiple of 8: the lowest bit says `ENCODING
    // UNCOMPRESSED`. Up to 1.3.x it is read as part of the size, which
    // decides nothing there but what `TS.INFO` says.
    let uncompressed = inner.uncompressed && inner.chunk_size.is_multiple_of(8);
    let chunk_size = inner.chunk_size as u64 | u64::from(uncompressed);
    w.write_all(&chunk_size.to_le_bytes())?;
    // Labels: write as count + (key, value) pairs
    w.write_all(&(inner.labels.len() as u32).to_le_bytes())?;
    for (lk, lv) in inner.labels.iter() {
        write_bytes(w, lk.as_bytes())?;
        write_bytes(w, lv.as_bytes())?;
    }
    if extended {
        write_bytes(w, inner.duplicate_policy.as_str().as_bytes())?;
        w.write_all(&(rules.len() as u32).to_le_bytes())?;
        for rule in rules.iter() {
            write_bytes(w, &crate::key_bytes::bytes_of(&rule.dest_key))?;
            write_bytes(w, rule.aggregation.name().as_bytes())?;
            w.write_all(&rule.bucket_duration.to_le_bytes())?;
            w.write_all(&rule.align_timestamp.to_le_bytes())?;
        }
    }
    if has_ignore {
        w.write_all(&[u8::from(source.is_some())])?;
    }
    if let Some(source) = source {
        write_bytes(w, &crate::key_bytes::bytes_of(source))?;
    }
    if has_ignore {
        w.write_all(&inner.ignore_max_time_diff.to_le_bytes())?;
        w.write_all(&inner.ignore_max_val_diff.to_bits().to_le_bytes())?;
    }
    Ok(())
}

/// What the time series of an image have of their links: whether any has a
/// compaction rule, and whether any names its source. It decides the
/// [`KDB_TS_LINKS_MAGIC`] and [`KDB_TS_UNDECIDED_MAGIC`] sections.
#[derive(Clone, Copy, Default)]
struct SeriesLinks {
    rules: bool,
    sources: bool,
    /// The node held rules it had not linked when the image was begun
    /// ([`links_undecided`]).
    undecided: bool,
}

#[cfg(test)]
thread_local! {
    /// For a test: the images this thread begins are begun as on a node
    /// that holds rules it has not linked.
    static UNDECIDED_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl SeriesLinks {
    /// For a whole image, begun now: read before the first series is, so
    /// that an image begun before the node linked its rules says they are
    /// undecided, and one begun after sees every link.
    fn for_image() -> SeriesLinks {
        #[cfg(test)]
        let here = UNDECIDED_HERE.get();
        #[cfg(not(test))]
        let here = false;
        SeriesLinks {
            undecided: here || links_undecided(),
            ..SeriesLinks::default()
        }
    }

    fn join(&mut self, other: SeriesLinks) {
        self.rules |= other.rules;
        self.sources |= other.sources;
        self.undecided |= other.undecided;
    }

    /// The section the image ends with, if any: with rules the node has
    /// still to link, [`KDB_TS_UNDECIDED_MAGIC`]; with rules and no series
    /// that names its source, [`KDB_TS_LINKS_MAGIC`]. An image of a node
    /// that holds no rule to link gets the undecided section from no
    /// writer, and is written byte for byte as before it.
    fn section(self) -> Option<&'static [u8; 8]> {
        if !self.rules {
            None
        } else if self.undecided {
            Some(KDB_TS_UNDECIDED_MAGIC)
        } else if !self.sources {
            Some(KDB_TS_LINKS_MAGIC)
        } else {
            None
        }
    }

    fn write_section(self, w: &mut impl Write) -> io::Result<()> {
        if let Some(magic) = self.section() {
            w.write_all(magic)?;
        }
        Ok(())
    }
}

/// The mark of a key kept out of eviction ([`TAG_BLESSED`]), if it is
/// `blessed`: after the key, before its type tag.
fn write_blessed(w: &mut impl Write, blessed: bool) -> io::Result<()> {
    if blessed {
        w.write_all(&[TAG_BLESSED])?;
    }
    Ok(())
}

/// [`write_kdb_entry`], noting in `links` what a time series has of its
/// links, as it is written, and marking a key kept out of eviction
/// ([`TAG_BLESSED`]) if it is `blessed`.
fn write_kdb_entry_noting(
    w: &mut impl Write,
    key: &(impl AsRef<[u8]> + ?Sized),
    value: crate::store::ValueRef<'_>,
    blessed: bool,
    links: &mut SeriesLinks,
) -> io::Result<()> {
    write_key(w, key.as_ref())?;
    write_blessed(w, blessed)?;
    match value {
        ValueRef::TimeSeries(arc) => write_series(w, &arc.read(), links),
        other => write_kdb_value(w, other),
    }
}

/// The compaction rules of the dataset, as `(database, destination,
/// source)`, ordered by destination and then source: what
/// [`link_compactions`] links. Read without holding writes, before they are
/// held, so that the pass over every key does not hold them; each is looked
/// at again as it is linked.
pub fn compaction_candidates(store: &crate::store::Store) -> Vec<(usize, String, String)> {
    let mut links: Vec<(usize, String, String)> = Vec::new();
    for (db, shards) in store.iter().enumerate() {
        for shard in shards.iter() {
            for (key, value) in crate::read_lock!(shard).iter() {
                let ValueRef::TimeSeries(series) = value else {
                    continue;
                };
                let series = series.read();
                if series.rules.is_empty() {
                    continue;
                }
                let name = crate::key_bytes::text_of(key);
                for rule in &series.rules {
                    links.push((db, rule.dest_key.clone(), name.to_string()));
                }
            }
        }
    }
    links.sort_unstable();
    links
}

/// How many links and refusals [`link_compactions`] logs one by one; the
/// rest are counted in its summary.
const LINKS_LOGGED: usize = 20;

/// Link the compactions the node holds as 1.1 kept them, a rule on its
/// source alone, if it holds any ([`links_undecided`]), and clear that.
/// `candidates` are [`compaction_candidates`], read before. Called with
/// writes held (`write_gate::cut`) by a node that is a master: at startup,
/// after it has loaded its data and has its write stream and before it
/// serves a client; as it is promoted, once its stream is its own; and after
/// the first write of a master that started with a saved resync point. Never
/// by a replica, which takes its links from its master's stream or full
/// sync.
///
/// Each link is made as `TS.CREATERULE` makes it on a source that has a rule
/// to the destination and a destination that names no source: the rule goes
/// to the end of the source's list, and the destination names the source.
/// And it goes to replicas and the AOF as that `TS.CREATERULE`, so that a
/// replica of any release from 1.2.1 on, and a later load of the AOF, end
/// with the same links; a link the node has already is left as it is. A
/// rule to a key that is not a series, to a series that names another
/// source, or to its own series links nothing. A series that two sources
/// have a rule to is linked to the first of them by name, as a compaction
/// has one source. The first [`LINKS_LOGGED`] links made and rules left
/// unlinked are logged one by one, and a summary counts them all. Returns
/// the links made.
///
/// A candidate whose source or rule is gone by the time writes are held
/// (its source renamed, moved to another database or swapped with `SWAPDB`
/// after the rules were read) links nothing. Then, with writes still held,
/// the rules are read again ([`compaction_candidates`]), and those not read
/// before are linked too, before the links are decided.
pub fn link_compactions(
    store: &crate::store::Store,
    repl_state: &crate::replication::ReplState,
    hub_tx: &crate::replication::HubTx,
    candidates: Vec<(usize, String, String)>,
) -> usize {
    if !links_undecided() {
        return 0;
    }
    // Nothing is swept meanwhile: a key past its time is linked as a
    // replica, which holds it until the master's `DEL`, has it.
    let _loading = crate::expiry::Loading::start();
    let (mut made, mut refused) = (0usize, 0usize);
    let mut read = candidates.clone();
    if link_candidates(
        store,
        repl_state,
        hub_tx,
        candidates,
        &mut made,
        &mut refused,
    ) {
        read.sort_unstable();
        let mut again = compaction_candidates(store);
        again.retain(|candidate| read.binary_search(candidate).is_err());
        link_candidates(store, repl_state, hub_tx, again, &mut made, &mut refused);
    }
    let unlisted = (made + refused).saturating_sub(LINKS_LOGGED);
    log_info!(
        "Time series: compaction rules kept as 1.1 kept them: {made} linked, {refused} not \
         linked{}",
        if unlisted > 0 {
            format!(" ({unlisted} of them not listed above)")
        } else {
            String::new()
        }
    );
    LINKS_UNDECIDED.store(false, std::sync::atomic::Ordering::Release);
    made
}

/// The pass of [`link_compactions`] over `candidates`, counting into `made`
/// and `refused`. Whether a candidate's source or rule was gone.
fn link_candidates(
    store: &crate::store::Store,
    repl_state: &crate::replication::ReplState,
    hub_tx: &crate::replication::HubTx,
    candidates: Vec<(usize, String, String)>,
    made: &mut usize,
    refused: &mut usize,
) -> bool {
    let mut gone = false;
    let series_at = |db: usize, key: &[u8]| -> Option<Arc<parking_lot::RwLock<TsInner>>> {
        let shard = store::get_shard(store.get(db)?, key);
        match crate::read_lock!(shard).peek_expiring(key) {
            Some((ValueRef::TimeSeries(inner), _)) => Some(Arc::clone(inner)),
            _ => None,
        }
    };
    // Each link made (`None`) or rule left unlinked (`Some(why)`), the first
    // `LINKS_LOGGED` of them: `seen` were before it.
    let note = |seen: usize, db: usize, source: &str, dest: &str, why: Option<String>| {
        if seen >= LINKS_LOGGED {
            return;
        }
        match why {
            None => log_info!(
                "Time series: the compaction rule {source} -> {dest} (db {db}), kept as 1.1 kept \
                 it, is linked, and sent to replicas and the AOF as TS.CREATERULE"
            ),
            Some(why) => log_warn!(
                "Time series: the compaction rule {source} -> {dest} (db {db}) is not linked: \
                 {why}"
            ),
        }
    };
    // A destination's sources first by name: the first is linked, and the
    // others find it named.
    for (db, dest_name, source_name) in candidates {
        if dest_name == source_name {
            let why = "a series does not feed itself".to_string();
            note(*made + *refused, db, &source_name, &dest_name, Some(why));
            *refused += 1;
            continue;
        }
        let dest_key = crate::key_bytes::bytes_of(&dest_name).into_owned();
        let source_key = crate::key_bytes::bytes_of(&source_name).into_owned();
        let Some(source) = series_at(db, &source_key) else {
            // Gone since the candidates were read (or renamed, or moved):
            // nothing to link here.
            gone = true;
            continue;
        };
        let Some(dest) = series_at(db, &dest_key) else {
            let why = format!("{dest_name} is not a time series");
            note(*made + *refused, db, &source_name, &dest_name, Some(why));
            *refused += 1;
            continue;
        };
        let named = dest.read().source.clone();
        match named {
            Some(named) if named == source_name => continue,
            Some(named) => {
                let why = format!(
                    "{dest_name} is the compaction of {named}, and a compaction has one source"
                );
                note(*made + *refused, db, &source_name, &dest_name, Some(why));
                *refused += 1;
                continue;
            }
            None => {}
        }
        let rule = {
            let mut source = source.write();
            let Some(at) = source.rules.iter().position(|r| r.dest_key == dest_name) else {
                gone = true;
                continue;
            };
            let rule = source.rules.remove(at);
            source.rules.push(rule.clone());
            rule
        };
        dest.write().source = Some(source_name.clone());
        crate::replication::replicate_expired(
            repl_state,
            hub_tx,
            db,
            &[
                b"TS.CREATERULE".to_vec(),
                source_key,
                dest_key,
                b"AGGREGATION".to_vec(),
                rule.aggregation.name().as_bytes().to_vec(),
                rule.bucket_duration.to_string().into_bytes(),
                rule.align_timestamp.to_string().into_bytes(),
            ],
        );
        note(*made + *refused, db, &source_name, &dest_name, None);
        *made += 1;
    }
    gone
}

/// The language section: `index`, its language, its language field (empty
/// for none), for each index with either set otherwise than the default.
/// Absent when there is none, so such an image is what it was before.
fn write_kdb_language_section(
    w: &mut impl Write,
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    let Some(store) = index_store else {
        return Ok(());
    };
    let guard = store.read();
    let mut set: Vec<&crate::vector::IndexDef> = guard
        .iter()
        .filter(|(key, def)| {
            !crate::vector::is_alias(key, def) && def.language != Default::default()
        })
        .map(|(_, def)| def)
        .collect();
    if set.is_empty() {
        return Ok(());
    }
    set.sort_by(|a, b| a.name.cmp(&b.name));
    w.write_all(KDB_LANGUAGE_MAGIC)?;
    w.write_all(&(set.len() as u32).to_le_bytes())?;
    for def in set {
        write_bytes(w, def.name.as_bytes())?;
        write_bytes(w, def.language.language.name().as_bytes())?;
        write_bytes(w, def.language.field.as_deref().unwrap_or("").as_bytes())?;
    }
    Ok(())
}

/// The score section: `index`, its default score, and its `SCORE_FIELD`
/// (empty for none), for each index that sets either otherwise than the
/// default. Absent when there is none.
fn write_kdb_score_section(
    w: &mut impl Write,
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    let Some(store) = index_store else {
        return Ok(());
    };
    let guard = store.read();
    let mut set: Vec<&crate::vector::IndexDef> = guard
        .iter()
        .filter(|(key, def)| {
            !crate::vector::is_alias(key, def)
                && (def.default_score != 1.0 || def.score_field.is_some())
        })
        .map(|(_, def)| def)
        .collect();
    if set.is_empty() {
        return Ok(());
    }
    set.sort_by(|a, b| a.name.cmp(&b.name));
    w.write_all(KDB_SCORE_MAGIC)?;
    w.write_all(&(set.len() as u32).to_le_bytes())?;
    for def in set {
        write_bytes(w, def.name.as_bytes())?;
        w.write_all(&def.default_score.to_bits().to_le_bytes())?;
        match &def.score_field {
            Some(field) => {
                w.write_all(&[1])?;
                write_bytes(w, field.as_bytes())?;
            }
            None => w.write_all(&[0])?,
        }
    }
    Ok(())
}

/// The `NOFREQS` section: the names of the indexes made with it. Absent when
/// there is none.
fn write_kdb_nofreqs_section(
    w: &mut impl Write,
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    let Some(store) = index_store else {
        return Ok(());
    };
    let guard = store.read();
    let mut names: Vec<&str> = guard
        .iter()
        .filter(|(key, def)| !crate::vector::is_alias(key, def) && def.nofreqs)
        .map(|(_, def)| def.name.as_str())
        .collect();
    if names.is_empty() {
        return Ok(());
    }
    names.sort_unstable();
    w.write_all(KDB_NOFREQS_MAGIC)?;
    w.write_all(&(names.len() as u32).to_le_bytes())?;
    for name in names {
        write_bytes(w, name.as_bytes())?;
    }
    Ok(())
}

/// The `FILTER` section: `(index, expression)` for each index created with `FILTER`.
fn write_kdb_filter_section(
    w: &mut impl Write,
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    let Some(store) = index_store else {
        return Ok(());
    };
    let guard = store.read();
    let mut entries: Vec<(&str, &str)> = guard
        .iter()
        .filter(|(key, def)| !crate::vector::is_alias(key, def))
        .filter_map(|(_, def)| Some((def.name.as_str(), def.filter.as_deref()?)))
        .collect();
    if entries.is_empty() {
        return Ok(());
    }
    entries.sort_unstable_by_key(|(name, _)| *name);
    w.write_all(KDB_FILTER_MAGIC)?;
    w.write_all(&(entries.len() as u32).to_le_bytes())?;
    for (name, expr) in entries {
        write_bytes(w, name.as_bytes())?;
        write_bytes(w, expr.as_bytes())?;
    }
    Ok(())
}

/// The document order section: the order of the documents of each index
/// that numbers them, as its postings keep it. Absent when no index holds a
/// document.
fn write_kdb_order_section(
    w: &mut impl Write,
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    let mut held = crate::memory_use::NotCounted::default();
    let written = OrderCapture::take(index_store).write(w, &mut held);
    let bytes = held.bytes();
    held.release(bytes);
    written
}

/// What the document order section is made of, as [`OrderCapture::take`]
/// copied it: by index, each id's number and key. Copied while writes are
/// held (a copy of the numbers and of the pointers to the keys), put in
/// order and written after.
#[derive(Default)]
struct OrderCapture {
    indexes: Vec<IndexOrder>,
}

/// Keys [`OrderCapture::write`] reads under one hold of an index's postings.
const KEYS_A_PART: usize = 1 << 14;

/// One index's part of an [`OrderCapture`]: its name, each id's number, the
/// ids in use, its postings, which the keys are read from after, and the
/// keys of the documents that left since (`Postings::order_capture`).
type IndexOrder = (
    String,
    Vec<u64>,
    crate::vector::postings::Bits,
    crate::vector::postings::SharedPostings,
    crate::vector::postings::CaptureLog,
);

impl OrderCapture {
    /// The order of every index's documents as it is now. An index whose
    /// documents a walk is putting in (`FT.CREATE` over keys already there,
    /// a rebuild) is left out: some of them have no place yet, and the
    /// snapshot's documents load by key.
    fn take(index_store: Option<&crate::vector::IndexStore>) -> Self {
        let mut capture = Self::default();
        let Some(store) = index_store else {
            return capture;
        };
        let guard = store.read();
        for (name, def) in guard.iter() {
            if crate::vector::is_alias(name, def) || !def.gives_ids() {
                continue;
            }
            let mut postings = def.postings.write();
            if postings.is_empty() || postings.walking() {
                continue;
            }
            let (written, live, left) = postings.order_capture();
            drop(postings);
            capture.indexes.push((
                def.name.clone(),
                written,
                live,
                std::sync::Arc::clone(&def.postings),
                left,
            ));
        }
        capture
    }

    /// Bytes the copy holds.
    fn bytes(&self) -> usize {
        self.indexes
            .iter()
            .map(|(_, written, live, _, _)| written.capacity() * 8 + live.bytes())
            .sum()
    }

    /// The section: each index's documents as the capture found them, first
    /// written first (by key where they share a number). What it lays out
    /// is counted in `held` while it is, and let go of after each index.
    fn write(
        mut self,
        w: &mut impl Write,
        held: &mut crate::memory_use::NotCounted,
    ) -> io::Result<()> {
        if self.indexes.is_empty() {
            return Ok(());
        }
        self.indexes.sort_by(|a, b| a.0.cmp(&b.0));
        w.write_all(KDB_ORDER_MAGIC)?;
        w.write_all(&(self.indexes.len() as u32).to_le_bytes())?;
        for (name, written, live, postings, left) in self.indexes {
            // The keys, read from the postings a part at a time: writes go
            // on meanwhile, and wait for no more than one part. A document
            // that left since the capture goes by the key it had (`left`),
            // whatever its id is given to.
            let mut keyed: Vec<(u64, std::sync::Arc<str>)> = Vec::with_capacity(live.count());
            let laid_out = keyed.capacity() * std::mem::size_of::<(u64, std::sync::Arc<str>)>();
            held.add(laid_out);
            let number = |id: u32| written.get(id as usize).copied().unwrap_or(u64::MAX);
            let mut ids = live.iter().peekable();
            while ids.peek().is_some() {
                let p = postings.peek();
                let gone = left.lock();
                for id in ids.by_ref().take(KEYS_A_PART) {
                    let key = gone.get(&id).or_else(|| p.key(id));
                    if let Some(key) = key {
                        keyed.push((number(id), std::sync::Arc::clone(key)));
                    }
                }
            }
            // The keys of the documents that left are held here, not by the
            // index: counted too.
            let gone: usize = {
                let gone = left.lock();
                gone.len() * 48 + gone.values().map(|key| key.len()).sum::<usize>()
            };
            held.add(gone);
            keyed.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            crate::aof::failpoint("snapshot-order-section");
            write_bytes(w, name.as_bytes())?;
            w.write_all(&(keyed.len() as u64).to_le_bytes())?;
            for (_, key) in &keyed {
                write_bytes(w, key.as_bytes())?;
            }
            drop(keyed);
            drop(left);
            held.release(laid_out + gone);
        }
        Ok(())
    }
}

/// Body of the document order section; the magic has already been
/// consumed. With `keep` unset nothing of it is kept.
fn read_order_section(
    r: &mut impl Read,
    keep: bool,
) -> io::Result<Vec<(String, crate::vector::postings::KeyList)>> {
    let not_text = |what: &str| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a document order {what} that is not UTF-8"),
        )
    };
    let mut orders = Vec::new();
    for _ in 0..read_u32_le(r)? {
        let index = String::from_utf8(read_bytes(r)?).map_err(|_| not_text("index name"))?;
        let count = read_u64_le(r)?;
        let mut keys = crate::vector::postings::KeyList::default();
        for _ in 0..count {
            if !keep {
                skip_bytes(r)?;
                continue;
            }
            // Into the one buffer; a length past a key's is read as it
            // comes (see `read_exactly`), not made room for at once.
            let len = read_u32_le(r)? as usize;
            if len <= 1 << 16 {
                r.read_exact(keys.room(len))?;
                keys.seal();
            } else {
                keys.push(&read_exactly(r, len)?);
            }
            if std::str::from_utf8(keys.get(keys.len() - 1)).is_err() {
                return Err(not_text("key"));
            }
        }
        if keep {
            orders.push((index, keys));
        }
    }
    Ok(orders)
}

/// Body of the `NOFREQS` section; the magic has already been consumed.
fn read_nofreqs_section(r: &mut impl Read, schemas: &mut [IndexSchema]) -> io::Result<()> {
    for _ in 0..read_u32_le(r)? {
        let index = String::from_utf8(read_bytes(r)?).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "bad NOFREQS index name utf8")
        })?;
        if let Some(schema) = schemas.iter_mut().find(|s| s.name == index) {
            schema.nofreqs = true;
        }
    }
    Ok(())
}

/// Body of the `FILTER` section; the magic has already been consumed.
fn read_filter_section(r: &mut impl Read, schemas: &mut [IndexSchema]) -> io::Result<()> {
    for _ in 0..read_u32_le(r)? {
        let index = String::from_utf8(read_bytes(r)?).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "bad FILTER index name utf8")
        })?;
        let expr = String::from_utf8(read_bytes(r)?).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "bad FILTER expression utf8")
        })?;
        // The section is whole, and one definition in it does not read: the
        // keys, and the other indexes, are loaded all the same.
        if let Err(e) = crate::commands::expr::parse_stored(&expr) {
            log_error!("{}", crate::vector::unreadable_filter(&index, &e));
        }
        if let Some(schema) = schemas.iter_mut().find(|s| s.name == index) {
            schema.filter = Some(expr);
        }
    }
    Ok(())
}

/// Body of the score section; the magic has already been consumed.
fn read_score_section(r: &mut impl Read, schemas: &mut [IndexSchema]) -> io::Result<()> {
    let text = |bytes: Vec<u8>| {
        String::from_utf8(bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad index score utf8"))
    };
    for _ in 0..read_u32_le(r)? {
        let index = text(read_bytes(r)?)?;
        let mut score = [0u8; 8];
        r.read_exact(&mut score)?;
        let mut present = [0u8; 1];
        r.read_exact(&mut present)?;
        let field = match present[0] {
            0 => None,
            1 => Some(text(read_bytes(r)?)?),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "bad index score field flag",
                ));
            }
        };
        if let Some(schema) = schemas.iter_mut().find(|s| s.name == index) {
            schema.default_score = f64::from_bits(u64::from_le_bytes(score));
            schema.score_field = field;
        }
    }
    Ok(())
}

/// Body of the language section; the magic has already been consumed. Not
/// best-effort: an index in another language indexes other words.
fn read_language_section(r: &mut impl Read, schemas: &mut [IndexSchema]) -> io::Result<()> {
    let text = |bytes: Vec<u8>| {
        String::from_utf8(bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad index language utf8"))
    };
    for _ in 0..read_u32_le(r)? {
        let index = text(read_bytes(r)?)?;
        let name = text(read_bytes(r)?)?;
        let field = text(read_bytes(r)?)?;
        let language = crate::vector::stem::Language::parse(&name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unknown language `{name}` for index `{index}`"),
            )
        })?;
        if let Some(schema) = schemas.iter_mut().find(|s| s.name == index) {
            schema.language = crate::vector::stem::LanguageOptions {
                language,
                field: (!field.is_empty()).then_some(field),
            };
        }
    }
    Ok(())
}

/// The libraries loaded now, as a `FUNCTION DUMP` payload: `None` when there
/// is none. In a build without Lua, the libraries of the image it loaded,
/// kept as they were ([`KEPT_FUNCTIONS`]): shared, not copied, by every save.
fn function_libraries() -> Option<std::sync::Arc<[u8]>> {
    #[cfg(feature = "lua")]
    let libraries = crate::commands::library_snapshot().map(std::sync::Arc::from);
    #[cfg(not(feature = "lua"))]
    let libraries = KEPT_FUNCTIONS.get();
    libraries
}

/// The function libraries a build without Lua was given (by a snapshot, an
/// AOF's preamble, a Redis RDB file or a master's full sync), as the payload
/// they came in. It cannot run them, but it writes them back unchanged into
/// every image it makes, so that going from the `full` or `lua` build to the
/// default one and back (the `kividb-full` and `kividb` packages, #732)
/// leaves them where they were. Replaced, like loaded libraries, by the next
/// image loaded, and emptied by `FUNCTION FLUSH` ([`flush_kept_functions`]).
/// A replica keeps the libraries of its last full sync: the `FUNCTION`
/// commands its master sends after it are refused here, and logged.
#[cfg(not(feature = "lua"))]
static KEPT_FUNCTIONS: KeptFunctions = KeptFunctions::new();

/// A payload held as it came: see [`KEPT_FUNCTIONS`].
#[cfg(not(feature = "lua"))]
struct KeptFunctions(std::sync::Mutex<Option<std::sync::Arc<[u8]>>>);

#[cfg(not(feature = "lua"))]
impl KeptFunctions {
    const fn new() -> Self {
        Self(std::sync::Mutex::new(None))
    }

    fn get(&self) -> Option<std::sync::Arc<[u8]>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, payload: Option<std::sync::Arc<[u8]>>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = payload;
    }
}

/// Whether a build without Lua holds function libraries it cannot run
/// ([`KEPT_FUNCTIONS`]). Unused by the binary; the tests read it.
#[cfg(not(feature = "lua"))]
#[allow(dead_code)]
pub fn holds_kept_functions() -> bool {
    KEPT_FUNCTIONS.get().is_some()
}

/// `FUNCTION FLUSH` in a build without Lua: the libraries it kept are
/// dropped, and its next snapshot has none. Propagated like any write, so
/// the AOF and the replicas drop theirs too.
#[cfg(not(feature = "lua"))]
pub fn flush_kept_functions() {
    KEPT_FUNCTIONS.set(None);
}

/// The function libraries' section, which closes a KDB image. Absent when
/// there are none, so such an image is what it was before they were kept.
fn write_kdb_functions_section(w: &mut impl Write, libraries: Option<&[u8]>) -> io::Result<()> {
    if let Some(payload) = libraries {
        w.write_all(KDB_FUNCTIONS_MAGIC)?;
        write_bytes(w, payload)?;
    }
    Ok(())
}

/// Load the function libraries an image kept ([`LoadedSnapshot::functions`]),
/// in place of those loaded, as Redis does with the ones in an RDB file: an
/// image without any leaves none.
///
/// A build without Lua cannot load them, and says so. It keeps them as they
/// came and writes them back into its next snapshot ([`KEPT_FUNCTIONS`]).
pub fn restore_functions(functions: Option<Vec<u8>>) -> io::Result<()> {
    #[cfg(feature = "lua")]
    crate::commands::restore_library_snapshot(functions.as_deref()).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the snapshot's function libraries cannot be loaded: {e}"),
        )
    })?;
    #[cfg(not(feature = "lua"))]
    KEPT_FUNCTIONS.set(functions.and_then(|payload| {
        // Only libraries it can read the names of: a payload of any other
        // shape would be handed on to a build with Lua, which refuses to
        // start on a snapshot whose libraries it cannot load.
        let Some(names) = function_library_names(&payload) else {
            log_warn!(
                "the snapshot's function libraries are not loaded and not kept: this build \
                 was made without Lua, and their payload cannot be read"
            );
            return None;
        };
        log_warn!(
            "the snapshot's function libraries {} are not loaded: this build was made \
             without Lua, so FUNCTION and FCALL are refused. They are kept as they are, \
             and saved again in this server's snapshots, for a build with Lua",
            names.join(", ")
        );
        Some(std::sync::Arc::from(payload))
    }));
    Ok(())
}

/// The library names in a `FUNCTION DUMP` payload of KiviDB's own: `KVFN`,
/// the format version, the number of libraries, then each one's name,
/// engine, code and function names, length-prefixed, and a checksum. Or in
/// Redis's, as a `dump.rdb`'s libraries are handed on. Read without Lua, so
/// a build without it can say which libraries it leaves out. `None` for a
/// payload of any other shape.
#[cfg_attr(feature = "lua", allow(dead_code))]
fn function_library_names(payload: &[u8]) -> Option<Vec<String>> {
    fn take<'a>(rest: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (head, tail) = rest.split_at_checked(n)?;
        *rest = tail;
        Some(head)
    }
    fn number(rest: &mut &[u8]) -> Option<usize> {
        Some(u32::from_le_bytes(take(rest, 4)?.try_into().ok()?) as usize)
    }
    fn blob<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
        let len = number(rest)?;
        take(rest, len)
    }
    let Some(mut rest) = payload.strip_prefix(b"KVFN") else {
        return redis_function_dump_names(payload);
    };
    number(&mut rest)?;
    let mut names = Vec::new();
    for _ in 0..number(&mut rest)? {
        names.push(String::from_utf8_lossy(blob(&mut rest)?).into_owned());
        blob(&mut rest)?;
        blob(&mut rest)?;
        for _ in 0..number(&mut rest)? {
            blob(&mut rest)?;
        }
    }
    (rest.len() == 8).then_some(names)
}

/// The library names in a Redis `FUNCTION DUMP` payload: each library's code
/// starts `#!lua name=...`. The version and CRC at the end are not read.
#[cfg_attr(feature = "lua", allow(dead_code))]
fn redis_function_dump_names(payload: &[u8]) -> Option<Vec<String>> {
    let mut rest = payload.get(..payload.len().checked_sub(10)?)?;
    let mut names = Vec::new();
    while let Some((&0xF5, after)) = rest.split_first() {
        rest = after;
        let code = rdb_read_string(&mut rest).ok()?;
        let first_line = code.split(|&b| b == b'\n').next()?;
        let name = String::from_utf8_lossy(first_line)
            .split_whitespace()
            .find_map(|word| word.strip_prefix("name=").map(str::to_string))?;
        names.push(name);
    }
    (rest.is_empty() && !names.is_empty()).then_some(names)
}

/// The index alias section: `(alias, index)` pairs.
pub fn write_kdb_alias_section(
    w: &mut impl Write,
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    let Some(store) = index_store else {
        return Ok(());
    };
    let guard = store.read();
    let aliases: Vec<(&String, &String)> = guard
        .iter()
        .filter(|(key, def)| crate::vector::is_alias(key, def))
        .map(|(key, def)| (key, &def.name))
        .collect();
    if !aliases.is_empty() {
        w.write_all(KDB_ALIAS_MAGIC)?;
        w.write_all(&(aliases.len() as u32).to_le_bytes())?;
        for (alias, index) in aliases {
            write_bytes(w, alias.as_bytes())?;
            write_bytes(w, index.as_bytes())?;
        }
    }
    drop(guard);
    write_kdb_field_options_section(w, store)?;
    write_kdb_synonyms_section(w, store)?;
    write_kdb_vector_types_section(w, store)
}

/// The vector types section: `index`, `field`, `type name`, for each vector
/// field whose type is not FLOAT32. Absent when there is none, so an image
/// with only FLOAT32 fields is what it was before the section existed.
fn write_kdb_vector_types_section(
    w: &mut impl Write,
    store: &crate::vector::IndexStore,
) -> io::Result<()> {
    let guard = store.read();
    let mut typed: Vec<(&str, &str, &str)> = guard
        .iter()
        .filter(|(key, def)| !crate::vector::is_alias(key, def))
        .flat_map(|(_, def)| {
            def.fields.iter().filter_map(|f| match &f.field_type {
                FieldType::Vector { data_type, .. }
                    if *data_type != crate::vector::VectorType::Float32 =>
                {
                    Some((def.name.as_str(), f.name.as_str(), data_type.name()))
                }
                _ => None,
            })
        })
        .collect();
    if typed.is_empty() {
        return Ok(());
    }
    typed.sort();
    w.write_all(KDB_VECTOR_TYPES_MAGIC)?;
    w.write_all(&(typed.len() as u32).to_le_bytes())?;
    for (index, field, ty) in typed {
        write_bytes(w, index.as_bytes())?;
        write_bytes(w, field.as_bytes())?;
        write_bytes(w, ty.as_bytes())?;
    }
    Ok(())
}

/// Body of the vector types section; the magic has already been consumed.
/// Not best-effort, as the field options are not: a FLOAT64 field read as
/// FLOAT32 indexes none of its documents.
fn read_vector_types_section(r: &mut impl Read, schemas: &mut [IndexSchema]) -> io::Result<()> {
    let text = |bytes: Vec<u8>| {
        String::from_utf8(bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad vector type utf8"))
    };
    for _ in 0..read_u32_le(r)? {
        let index = text(read_bytes(r)?)?;
        let field = text(read_bytes(r)?)?;
        let ty = text(read_bytes(r)?)?;
        let ty = crate::vector::VectorType::parse(&ty).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unknown vector type `{ty}` for field `{field}`"),
            )
        })?;
        let target = schemas
            .iter_mut()
            .filter(|s| s.name == index)
            .flat_map(|s| s.fields.iter_mut())
            .find(|f| f.name == field);
        if let Some(SchemaField {
            field_type: FieldType::Vector { data_type, .. },
            ..
        }) = target
        {
            *data_type = ty;
        }
    }
    Ok(())
}

/// The synonyms and dictionaries section: each index's synonym groups
/// (`FT.SYNUPDATE`), then every dictionary (`FT.DICTADD`). Neither was saved
/// before: a restart, or a replica's full sync, came back without them.
fn write_kdb_synonyms_section(
    w: &mut impl Write,
    store: &crate::vector::IndexStore,
) -> io::Result<()> {
    let dicts = crate::vector::dict_store_for(store);
    let dicts = dicts.as_ref().map(|dicts| dicts.read());
    let guard = store.read();
    let mut with_synonyms: Vec<&crate::vector::IndexDef> = guard
        .iter()
        .filter(|(key, def)| !crate::vector::is_alias(key, def) && !def.synonyms.is_empty())
        .map(|(_, def)| def)
        .collect();
    with_synonyms.sort_by(|a, b| a.name.cmp(&b.name));
    let mut dictionaries: Vec<(&String, &ahash::AHashSet<String>)> = dicts
        .iter()
        .flat_map(|dicts| dicts.iter())
        .filter(|(_, terms)| !terms.is_empty())
        .collect();
    dictionaries.sort_by(|a, b| a.0.cmp(b.0));
    if with_synonyms.is_empty() && dictionaries.is_empty() {
        return Ok(());
    }

    w.write_all(KDB_SYNONYMS_MAGIC)?;
    w.write_all(&(with_synonyms.len() as u32).to_le_bytes())?;
    for def in with_synonyms {
        write_bytes(w, def.name.as_bytes())?;
        let mut groups: Vec<(&String, &Vec<String>)> = def.synonyms.iter().collect();
        groups.sort();
        w.write_all(&(groups.len() as u32).to_le_bytes())?;
        for (id, terms) in groups {
            write_bytes(w, id.as_bytes())?;
            w.write_all(&(terms.len() as u32).to_le_bytes())?;
            for term in terms {
                write_bytes(w, term.as_bytes())?;
            }
        }
    }
    w.write_all(&(dictionaries.len() as u32).to_le_bytes())?;
    for (name, terms) in dictionaries {
        write_bytes(w, name.as_bytes())?;
        let mut terms: Vec<&String> = terms.iter().collect();
        terms.sort();
        w.write_all(&(terms.len() as u32).to_le_bytes())?;
        for term in terms {
            write_bytes(w, term.as_bytes())?;
        }
    }
    Ok(())
}

/// Body of the synonyms and dictionaries section; the magic has already been
/// consumed. Synonyms go on the schemas read earlier in the image.
fn read_synonyms_section(
    r: &mut impl Read,
    schemas: &mut [IndexSchema],
) -> io::Result<Vec<(String, Vec<String>)>> {
    let text = |bytes: Vec<u8>| {
        String::from_utf8(bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad synonym utf8"))
    };
    let terms = |r: &mut dyn Read| -> io::Result<Vec<String>> {
        let mut r = r;
        let mut out = Vec::new();
        for _ in 0..read_u32_le(&mut r)? {
            out.push(text(read_bytes(&mut r)?)?);
        }
        Ok(out)
    };
    for _ in 0..read_u32_le(r)? {
        let index = text(read_bytes(r)?)?;
        let mut groups = crate::vector::SynonymGroups::new();
        for _ in 0..read_u32_le(r)? {
            let id = text(read_bytes(r)?)?;
            groups.insert(id, terms(r)?);
        }
        if let Some(schema) = schemas.iter_mut().find(|s| s.name == index) {
            schema.synonyms = groups;
        }
    }
    let mut dictionaries = Vec::new();
    for _ in 0..read_u32_le(r)? {
        let name = text(read_bytes(r)?)?;
        dictionaries.push((name, terms(r)?));
    }
    Ok(dictionaries)
}

/// The field options section: for each index that has any, its stopwords and
/// each field's options, written as the words `FT.CREATE` takes them in.
///
/// Words rather than a layout of its own, so that an option added later needs
/// no change here: what `FieldOptions::words` writes, `FieldOptions::consume`
/// reads.
fn write_kdb_field_options_section(
    w: &mut impl Write,
    store: &crate::vector::IndexStore,
) -> io::Result<()> {
    let guard = store.read();
    let plain = crate::vector::FieldOptions::default();
    let defs: Vec<&crate::vector::IndexDef> = guard
        .iter()
        .filter(|(key, def)| !crate::vector::is_alias(key, def))
        .map(|(_, def)| def)
        .filter(|def| {
            def.stopwords.is_some()
                || def.fields.iter().any(|f| {
                    f.options != plain
                        || matches!(f.field_type, FieldType::Geo | FieldType::GeoShape { .. })
                })
        })
        .collect();
    if defs.is_empty() {
        return Ok(());
    }
    w.write_all(KDB_FIELD_OPTIONS_MAGIC)?;
    w.write_all(&(defs.len() as u32).to_le_bytes())?;
    for def in defs {
        write_bytes(w, def.name.as_bytes())?;
        match &def.stopwords {
            None => w.write_all(&[0])?,
            Some(words) => {
                w.write_all(&[1])?;
                w.write_all(&(words.len() as u32).to_le_bytes())?;
                for word in words.iter() {
                    write_bytes(w, word.as_bytes())?;
                }
            }
        }
        w.write_all(&(def.fields.len() as u32).to_le_bytes())?;
        for field in &def.fields {
            write_bytes(w, field.name.as_bytes())?;
            let mut words = field.options.words(&field.field_type);
            if matches!(field.field_type, FieldType::Geo) {
                words.insert(0, GEO_FIELD_MARKER.to_string());
            }
            if let FieldType::GeoShape { flat } = field.field_type {
                words.insert(0, if flat { "FLAT" } else { "SPHERICAL" }.to_string());
                words.insert(0, GEOSHAPE_FIELD_MARKER.to_string());
            }
            if let Some(alias) = &field.options.alias {
                words.insert(0, alias.clone());
                words.insert(0, "AS".to_string());
            }
            w.write_all(&(words.len() as u32).to_le_bytes())?;
            for word in &words {
                write_bytes(w, word.as_bytes())?;
            }
        }
    }
    Ok(())
}

/// Body of the field options section; the magic has already been consumed.
/// The options are put on the schemas read earlier in the image.
fn read_field_options_section(
    r: &mut impl Read,
    schemas: &mut [IndexSchema],
    systems: &mut Vec<(String, String)>,
) -> io::Result<()> {
    let text = |bytes: Vec<u8>| {
        String::from_utf8(bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad field option utf8"))
    };
    let bad = |what: String| io::Error::new(io::ErrorKind::InvalidData, what);
    for _ in 0..read_u32_le(r)? {
        let index = text(read_bytes(r)?)?;
        let mut flag = [0u8];
        r.read_exact(&mut flag)?;
        let stopwords = if flag[0] == 0 {
            None
        } else {
            let mut words = Vec::new();
            for _ in 0..read_u32_le(r)? {
                words.push(text(read_bytes(r)?)?);
            }
            Some(words)
        };
        let mut schema = schemas.iter_mut().find(|s| s.name == index);
        if let Some(schema) = schema.as_deref_mut() {
            schema.stopwords = stopwords;
        }
        for _ in 0..read_u32_le(r)? {
            let field_name = text(read_bytes(r)?)?;
            let mut words: Vec<Vec<u8>> = Vec::new();
            for _ in 0..read_u32_le(r)? {
                words.push(read_bytes(r)?);
            }
            let Some(field) = schema
                .as_deref_mut()
                .and_then(|s| s.fields.iter_mut().find(|f| f.name == field_name))
            else {
                continue;
            };
            let mut words: Vec<&[u8]> = words.iter().map(|w| w.as_slice()).collect();
            let mut options = crate::vector::FieldOptions::default();
            if words.first().is_some_and(|w| *w == b"AS") && words.len() >= 2 {
                options.alias = Some(String::from_utf8_lossy(words[1]).into_owned());
                words.drain(..2);
            }
            // A GEO field's marker: what a reader that does not know GEO
            // fields refuses the image at (see `SCHEMA_FIELD_GEO`).
            if matches!(field.field_type, FieldType::Geo) {
                if words
                    .first()
                    .is_some_and(|w| *w == GEO_FIELD_MARKER.as_bytes())
                {
                    words.remove(0);
                } else {
                    return Err(bad(format!(
                        "GEO field `{field_name}` without its marker in the field options"
                    )));
                }
            }
            // A GEOSHAPE field's marker and coordinate system.
            if let FieldType::GeoShape { flat } = &mut field.field_type {
                let system = match words.as_slice() {
                    [marker, system, ..] if *marker == GEOSHAPE_FIELD_MARKER.as_bytes() => {
                        system.to_vec()
                    }
                    _ => {
                        return Err(bad(format!(
                            "GEOSHAPE field `{field_name}` without its marker in the field options"
                        )));
                    }
                };
                *flat = match system.as_slice() {
                    b"FLAT" => true,
                    b"SPHERICAL" => false,
                    other => {
                        return Err(bad(format!(
                            "GEOSHAPE field `{field_name}` with coordinate system `{}`",
                            String::from_utf8_lossy(other)
                        )));
                    }
                };
                words.drain(..2);
                systems.push((index.clone(), field_name.clone()));
            }
            let mut at = 0usize;
            options
                .consume(&field_name, &field.field_type, &words, &mut at)
                .map_err(bad)?;
            if at != words.len() {
                return Err(bad(format!(
                    "unknown option `{}` for field `{field_name}`",
                    String::from_utf8_lossy(words[at])
                )));
            }
            field.options = options;
        }
    }
    Ok(())
}

/// Body of the alias section; the magic has already been consumed.
fn read_alias_section(r: &mut impl Read) -> io::Result<Vec<(String, String)>> {
    let count = read_u32_le(r)? as usize;
    let mut aliases = Vec::with_capacity(count.min(1024));
    let text = |bytes: Vec<u8>| {
        String::from_utf8(bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad index alias utf8"))
    };
    for _ in 0..count {
        let alias = text(read_bytes(r)?)?;
        let index = text(read_bytes(r)?)?;
        aliases.push((alias, index));
    }
    Ok(aliases)
}

/// Write a snapshot of owned values (no key expiries: see
/// [`write_kdb_image`]) to `path`, replacing whatever is there atomically.
///
/// The image is written to a sibling temp file, fsynced, and renamed into
/// place. Writing straight into `path` (as this used to) truncates the only
/// good copy first, so a crash or a full disk mid-save left a torn file where
/// the previous snapshot had been.
// Unused by the binary, which writes from a capture of the keyspace; the
// library exports it and the snapshot tests are written against it.
#[allow(dead_code)]
pub fn write_snapshot<K: AsRef<[u8]>>(
    path: &str,
    maps: &[HashMap<K, KiviDBValue>],
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    let display_path = std::env::current_dir()
        .map(|d| d.join(path))
        .unwrap_or_else(|_| std::path::PathBuf::from(path));

    log_info!("Saving snapshot → {}", display_path.display());
    // Unique per writer: SAVE, BGSAVE and the shutdown path can overlap, and
    // two of them sharing one temp name would interleave into a corrupt file.
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp_path = format!(
        "{path}.{}.{}.tmp",
        std::process::id(),
        TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let result = (|| -> io::Result<()> {
        let raw = PacedFile::new(File::create(&tmp_path)?);
        let mut file = BufWriter::with_capacity(1 << 20, raw); // 1 MiB write buffer
        write_kdb_image(&mut file, maps, index_store)?;
        file.flush()?;
        file.get_ref().sync_all()?;
        drop(file);
        std::fs::rename(&tmp_path, path)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }

    log_info!(
        "Snapshot saved  → {} ({} databases)",
        display_path.display(),
        maps.len()
    );
    Ok(())
}

fn write_index_schema(w: &mut impl Write, def: &crate::vector::IndexDef) -> io::Result<()> {
    write_bytes(w, def.name.as_bytes())?;
    w.write_all(&(def.db_index as u32).to_le_bytes())?;
    let on_byte: u8 = match def.on {
        IndexOn::Hash => 0,
        IndexOn::Json => 1,
    };
    w.write_all(&[on_byte])?;

    w.write_all(&(def.prefixes.len() as u32).to_le_bytes())?;
    for p in &def.prefixes {
        write_bytes(w, p.as_bytes())?;
    }

    w.write_all(&(def.fields.len() as u32).to_le_bytes())?;
    for f in &def.fields {
        write_bytes(w, f.name.as_bytes())?;
        match &f.field_type {
            FieldType::Text => w.write_all(&[SCHEMA_FIELD_TEXT])?,
            FieldType::Tag => w.write_all(&[SCHEMA_FIELD_TAG])?,
            FieldType::Numeric => w.write_all(&[SCHEMA_FIELD_NUMERIC])?,
            FieldType::Geo => w.write_all(&[SCHEMA_FIELD_GEO])?,
            // The coordinate system is in the field options section.
            FieldType::GeoShape { .. } => w.write_all(&[SCHEMA_FIELD_GEOSHAPE])?,
            // The type is in the vector types section.
            FieldType::Vector {
                algo, dim, metric, ..
            } => {
                w.write_all(&[SCHEMA_FIELD_VECTOR])?;
                match algo {
                    VectorAlgo::Flat => {
                        w.write_all(&[VECTOR_ALGO_FLAT])?;
                    }
                    VectorAlgo::Hnsw {
                        m,
                        ef_construction,
                        ef_runtime,
                    } => {
                        w.write_all(&[VECTOR_ALGO_HNSW])?;
                        w.write_all(&(*m as u32).to_le_bytes())?;
                        w.write_all(&(*ef_construction as u32).to_le_bytes())?;
                        w.write_all(&(*ef_runtime as u32).to_le_bytes())?;
                    }
                }
                w.write_all(&(*dim as u32).to_le_bytes())?;
                let metric_byte: u8 = match metric {
                    DistanceMetric::Cosine => 0,
                    DistanceMetric::L2 => 1,
                    DistanceMetric::InnerProduct => 2,
                };
                w.write_all(&[metric_byte])?;
            }
        }
    }
    Ok(())
}

pub fn load_snapshot(path: &str) -> io::Result<LoadedSnapshot> {
    load_snapshot_with(|| File::open(path).map(BufReader::new))
        .map(|(loaded, _)| loaded)
        .map_err(|e| refusal_of_file(e, path))
}

/// Read a KDB image from anything byte-shaped.
///
/// Split out from [`load_snapshot`] so the AOF preamble — the same format,
/// living at an offset inside `appendonly.aof` rather than in its own file —
/// can be read without being copied out to disk first.
///
/// It is read once: an image that 1.2.0 wrote with the empty key in a
/// database before its last one is not read (see [`read_retrying`]). The
/// server reads its images with [`load_snapshot`], [`load_snapshot_bytes`]
/// and [`load_snapshot_with`].
///
/// What reads it is `RESTORE`, whose payload is an image of one database:
/// read once, it reads one way only. In the last database, the only one, the
/// byte after a 0 tells 1.2.0's empty key from the database's end: what
/// follows the end is the end of the image or a section, which opens with
/// `KIVI`, never with a type tag.
pub fn load_snapshot_from(r: impl Read) -> io::Result<LoadedSnapshot> {
    read_image(r, true, &[], &mut Vec::new(), server_databases()).map(|(loaded, _)| loaded)
}

/// The databases a snapshot may have keys in (see [`SNAPSHOT_DATABASES`]):
/// database 0 alone on a cluster node ([`SNAPSHOT_CLUSTER`]).
fn server_databases() -> usize {
    if SNAPSHOT_CLUSTER.load(std::sync::atomic::Ordering::Relaxed) {
        1
    } else {
        SNAPSHOT_DATABASES.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// [`load_snapshot_from`] for an image in memory, read again as
/// [`read_retrying`] says if it has to be.
pub fn load_snapshot_bytes(image: &[u8]) -> io::Result<LoadedSnapshot> {
    read_retrying(|| Ok(image), true, server_databases()).map(|(loaded, _, _)| loaded)
}

/// Load the image that `open` opens, opening it again as [`read_retrying`]
/// says if it has to be. Returns the reader of the reading that loaded it.
pub fn load_snapshot_with<R: Read>(
    open: impl FnMut() -> io::Result<R>,
) -> io::Result<(LoadedSnapshot, R)> {
    read_retrying(open, true, server_databases()).map(|(loaded, _, reader)| (loaded, reader))
}

/// Read a KDB image from beginning to end without keeping any of it, and
/// return how many keys it holds.
///
/// This is how a replica finds out that a full-sync payload is whole and
/// readable *before* it gives up the dataset it already has: every key and
/// value is parsed, exactly as loading would, and dropped. It costs the
/// memory of one value at a time.
///
/// Every database has to end where the writer ends it, as in loading.
pub fn verify_snapshot(image: &[u8]) -> io::Result<usize> {
    read_retrying(|| Ok(image), false, server_databases()).map(|(_, keys, _)| keys)
}

/// Readings [`read_retrying`] makes of one image at least (see
/// [`readings_for`]).
const READINGS: usize = 32;

/// Readings [`read_retrying`] makes of one image at most, whatever the
/// server's databases; and the most database ends [`read_image`] notes.
const MAX_READINGS: usize = 1024;

/// Readings [`read_retrying`] makes of one image at most, for a server of
/// `databases` databases: [`READINGS`] and two for each database, for an
/// image whose every database can have its end read again (#441) to be read
/// every way it can be. Never more than [`MAX_READINGS`].
fn readings_for(databases: usize) -> usize {
    READINGS
        .saturating_add(databases.saturating_mul(2))
        .min(MAX_READINGS)
}

/// Read the image `open` opens with [`read_image`], and if that fails, again
/// with the empty key as 1.2.0 wrote it in a database before the last.
///
/// 1.2.0 wrote the empty key with the length that ends a database (#441). In
/// the last database the reader tells the two apart by the byte after it.
/// Before the last one it cannot always: that byte begins the next database,
/// and a first key 1 to 15 bytes long has a length whose first byte is also a
/// type tag. So the image is read as written by 1.2.1 first, and only if that
/// fails, again with such an end read as the empty key, earliest first. A
/// wrong guess reads what follows as a value, which as a rule fails soon
/// after. 1.2.0 wrote at most one empty key per database.
///
/// The image is opened again for each reading, and read no more than
/// [`readings_for`] the server's databases times. A reading that fails other
/// than on what it read (the disk, the network) ends it. If none loads the
/// image, the first reading's error is returned.
///
/// Every such reading is made, a reading that loads the image read again
/// with one more such end too, and none of them keeps what it reads, nor
/// holds a value's bytes (see [`read_image`]). Two readings never read the
/// same keys: the one that takes a database's end for the empty key has an
/// entry more in that database than the other. So if two load the image, it
/// is refused (see [`ReadsMoreThanOneWay`]), as it is if they could not all
/// be made: the readings run out, or one fails on the disk. Only once one
/// reading alone loads it is it read again, that once, to keep what it
/// reads: no more memory is taken than one reading of it takes.
///
/// An image that the first reading loads, as every image 1.2.1 writes, is
/// read once.
fn read_retrying<R: Read>(
    open: impl FnMut() -> io::Result<R>,
    keep: bool,
    databases: usize,
) -> io::Result<(LoadedSnapshot, usize, R)> {
    read_retrying_within(open, keep, databases, readings_for(databases))
        .map(|(loaded, keys, reader, _)| (loaded, keys, reader))
}

/// The databases [`check_image_file`] reads an image for: as many as an
/// image can have keys in, as a tool does not know the server's.
const CHECK_DATABASES: usize = 1 << 16;

/// Read the snapshot at `path` (plain or compressed) through, as a server
/// loads it, holding none of it (`kividb kdb-compress` and `kdb-decompress`,
/// #879). Returns its keys, and whether it loads only as 1.2.0 wrote the
/// empty key (#441), a reading a compressed snapshot is not given.
pub fn check_image_file(path: &std::path::Path) -> io::Result<(usize, bool)> {
    read_retrying_within(
        || File::open(path).map(BufReader::new),
        false,
        CHECK_DATABASES,
        readings_for(CHECK_DATABASES),
    )
    .map(|(_, keys, _, plan)| (keys, !plan.is_empty()))
}

/// [`read_retrying`], with no more than `most` readings.
fn read_retrying_within<R: Read>(
    mut open: impl FnMut() -> io::Result<R>,
    keep: bool,
    databases: usize,
    most: usize,
) -> io::Result<(LoadedSnapshot, usize, R, Vec<usize>)> {
    let mut reader = open()?;
    let mut ends = Vec::new();
    let first_error = match read_image(&mut reader, keep, &[], &mut ends, databases) {
        Ok((loaded, keys)) => return Ok((loaded, keys, reader, Vec::new())),
        // Read whole, and refused for its databases (#482).
        Err(e) if is_past_databases(&e) => return Err(e),
        // A compressed snapshot, damaged or not read whole: no 1.2.0 wrote
        // one, so there is no other way to read it (#879).
        Err(e) if blocks::is_refusal(&e) => return Err(e),
        Err(e) if !is_layout(&e) => return Err(e),
        Err(e) => e,
    };
    // Readings still to make, latest pushed first: each a reading made
    // before, with one database more read as holding the empty key. Never
    // more than the readings left.
    let mut plans: Vec<Vec<usize>> = Vec::new();
    // Whether a reading there was no room for was left out.
    let mut left_out = !push_plans(&mut plans, &[], &ends, most - 1);
    let mut readings = 1;
    // The reading that loads the image, if one does: the databases it reads
    // the empty key in, and its refusal for a key or an index in a database
    // past the server's (#482), if it is refused for that.
    let mut loads: Option<(Vec<usize>, Option<io::Error>)> = None;
    while let Some(plan) = plans.pop() {
        if readings == most {
            left_out = true;
            break;
        }
        readings += 1;
        let mut reader = match open() {
            Ok(reader) => reader,
            Err(e) if loads.is_some() => return Err(not_all_read(e)),
            Err(_) => return Err(first_error),
        };
        let mut ends = Vec::new();
        let past = match read_image(&mut reader, false, &plan, &mut ends, databases) {
            Ok(_) => None,
            // Read whole: it loads but for its databases.
            Err(e) if is_past_databases(&e) => Some(e),
            Err(e) if !is_layout(&e) => {
                if loads.is_some() {
                    return Err(not_all_read(e));
                }
                log_warn!(
                    "snapshot: reading it again failed ({e}); what the first reading found is \
                     returned"
                );
                break;
            }
            Err(_) => {
                let room = most.saturating_sub(readings + plans.len());
                left_out |= !push_plans(&mut plans, &plan, &ends, room);
                continue;
            }
        };
        if let Some((first, _)) = &loads {
            return Err(reads_more_than_one_way_error(first, &plan));
        }
        loads = Some((plan.clone(), past));
        let room = most.saturating_sub(readings + plans.len());
        left_out |= !push_plans(&mut plans, &plan, &ends, room);
    }
    let Some((plan, past)) = loads else {
        if readings > 1 {
            log_warn!(
                "snapshot could not be read as KiviDB writes it, nor in {} more reading(s) with \
                 the empty key where 1.2.0 could have written it (#441){}",
                readings - 1,
                if readings == most {
                    ", the most it is read"
                } else {
                    ""
                }
            );
        }
        return Err(first_error);
    };
    if left_out {
        return Err(not_all_read(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("it can be read more ways than the {most} readings made of an image"),
        )));
    }
    if let Some(past) = past {
        return Err(past);
    }
    // The one reading that loads it, made again to keep what it reads.
    let mut reader = open()?;
    let (loaded, keys) = read_image(&mut reader, keep, &plan, &mut Vec::new(), databases)?;
    log_warn!(
        "snapshot was written by KiviDB 1.2.0 with the empty key in database(s) {plan:?}, \
         where 1.2.0 ends a database (#441): read as the empty key, the one reading of {} that \
         loads it",
        readings
    );
    Ok((loaded, keys, reader, plan))
}

/// Whether a reading failed on what it read, not on the disk or the network.
fn is_layout(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
    )
}

/// [`read_retrying`]'s next readings after one with `plan`: `plan` and one of
/// the databases in `ends` after the last in it, the earliest `room` of them,
/// pushed so that the earliest is read first. Whether every one was pushed.
fn push_plans(plans: &mut Vec<Vec<usize>>, plan: &[usize], ends: &[usize], room: usize) -> bool {
    let after = plan.last().map_or(0, |&db| db + 1);
    let all: Vec<usize> = ends.iter().copied().filter(|&db| db >= after).collect();
    // `read_image` notes no more than MAX_READINGS ends: there can be more.
    let whole = all.len() <= room && ends.len() < MAX_READINGS;
    for &db in all.iter().take(room).rev() {
        let mut more = plan.to_vec();
        more.push(db);
        plans.push(more);
    }
    whole
}

/// The refusal of an image that two readings of [`read_retrying`]'s load,
/// or that it could not read every way it can be read: loading one reading
/// of it could load keys under other names, or other values, than were
/// saved.
#[derive(Debug)]
struct ReadsMoreThanOneWay(String);

impl std::fmt::Display for ReadsMoreThanOneWay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReadsMoreThanOneWay {}

/// Whether `e` is the refusal of an image that reads more than one way.
pub fn reads_more_than_one_way(e: &io::Error) -> bool {
    e.get_ref()
        .is_some_and(|inner| inner.is::<ReadsMoreThanOneWay>())
}

/// `e`, the refusal of the image in the file `what` as one that reads more
/// than one way, with the file named and what to do about it. Any other
/// error as it is.
pub fn refusal_of_file(e: io::Error, what: &str) -> io::Error {
    if !reads_more_than_one_way(&e) {
        return e;
    }
    io::Error::new(
        e.kind(),
        ReadsMoreThanOneWay(format!(
            "{what}: {e}. It is not loaded: restore the data from another copy (an AOF, a \
             replica or a backup)"
        )),
    )
}

/// `e`, the refusal of a full-sync payload as one that reads more than one
/// way, with what to do about it: the master wrote it with 1.2.0's empty
/// key. Any other error as it is.
pub fn refusal_of_payload(e: io::Error) -> io::Error {
    if !reads_more_than_one_way(&e) {
        return e;
    }
    io::Error::new(
        e.kind(),
        ReadsMoreThanOneWay(format!(
            "{e}. It is not loaded: upgrade the master to KiviDB 1.2.1, or if it runs 1.2.1, \
             have it save again (SAVE), and let the replica sync again"
        )),
    )
}

/// The refusal of an image that the readings `first` and `other` (the
/// databases each reads 1.2.0's empty key in) both load.
fn reads_more_than_one_way_error(first: &[usize], other: &[usize]) -> io::Error {
    let why = format!(
        "the snapshot can be read more than one way, with different keys: as written by KiviDB \
         1.2.0 with the empty key (#441) in database(s) {first:?}, or in database(s) {other:?}"
    );
    log_error!("{why}; it is not loaded");
    io::Error::new(io::ErrorKind::InvalidData, ReadsMoreThanOneWay(why))
}

/// The refusal of an image that one reading loads, when the other readings
/// it can be read in could not all be made, for `e`.
fn not_all_read(e: io::Error) -> io::Error {
    let why = format!(
        "the snapshot was written by KiviDB 1.2.0 with the empty key (#441), and one reading of \
         it loads, but not every other reading of it could be made to rule out that another \
         loads too ({e})"
    );
    log_error!("{why}; it is not loaded");
    io::Error::new(e.kind(), ReadsMoreThanOneWay(why))
}

/// Pass over `len` bytes of `r`, holding none of them.
fn skip_exactly(r: &mut impl Read, len: usize) -> io::Result<()> {
    let passed = io::copy(&mut Read::take(&mut *r, len as u64), &mut io::sink())?;
    if passed != len as u64 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

/// [`read_bytes`], passed over.
fn skip_bytes(r: &mut impl Read) -> io::Result<()> {
    let len = read_u32_le(r)? as usize;
    skip_exactly(r, len)
}

/// [`read_bytes`] passed over, and whether the bytes were UTF-8.
fn skip_text(r: &mut impl Read) -> io::Result<bool> {
    let mut left = read_u32_le(r)? as usize;
    let mut buf = [0u8; 8192];
    // The bytes of a character cut at the end of the last piece.
    let mut carried = 0;
    while left > 0 {
        let take = (buf.len() - carried).min(left);
        r.read_exact(&mut buf[carried..carried + take])?;
        left -= take;
        let filled = carried + take;
        carried = 0;
        if let Err(e) = std::str::from_utf8(&buf[..filled]) {
            if e.error_len().is_some() {
                skip_exactly(r, left)?;
                return Ok(false);
            }
            buf.copy_within(e.valid_up_to()..filled, 0);
            carried = filled - e.valid_up_to();
        }
    }
    Ok(carried == 0)
}

/// Whether [`skip_value`] passes over a value of type `tag`.
fn skipped(tag: u8) -> bool {
    matches!(
        tag,
        TAG_STRING | TAG_LIST | TAG_HASH | TAG_SET | TAG_SORTEDSET | TAG_JSON
    )
}

/// Pass over a value of type `tag` (see [`skipped`]), refusing what its
/// reading refuses, holding none of it.
fn skip_value(r: &mut impl Read, tag: u8) -> io::Result<()> {
    match tag {
        TAG_STRING | TAG_JSON => skip_bytes(r),
        TAG_LIST | TAG_SET => {
            for _ in 0..read_u32_le(r)? {
                skip_bytes(r)?;
            }
            Ok(())
        }
        TAG_HASH => {
            for _ in 0..read_u32_le(r)? {
                if !skip_text(r)? {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "bad hash field"));
                }
                skip_bytes(r)?;
            }
            Ok(())
        }
        TAG_SORTEDSET => {
            for _ in 0..read_u32_le(r)? {
                skip_bytes(r)?;
                if zset_score(f64::from_le_bytes(read_u64_le(r)?.to_le_bytes())).is_none() {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, NAN_SCORE));
                }
            }
            Ok(())
        }
        _ => unreachable!("no value of type {tag} is passed over"),
    }
}

/// The reader behind [`load_snapshot_from`] and [`verify_snapshot`]. With
/// `keep` unset nothing is retained; the count of keys read is returned
/// either way.
///
/// The empty key as 1.2.0 wrote it (#441), a key length of 0 and then the
/// key's type tag, is read where a database's first 0 can only be that: in
/// the last database, where an end is followed by the end of the image or a
/// section, which opens with `KIVI`, never with a tag. And in the databases
/// `legacy` names (see [`read_retrying`]). The other databases whose first
/// 0 was read as their end, and is followed by a byte that is a tag, are
/// added to `ends` (no more than [`READINGS`] of them).
///
/// A reading that takes 1.2.0's empty key reads an image 1.2.0 wrote, which
/// holds only sections 1.2.0 knows: it does not pass over a section it does
/// not know, as other readings do. No reading passes over a section that is
/// cut short or cannot be used.
///
/// With `keep` unset, the bytes of keys, of strings, lists, hashes, sets,
/// sorted sets and JSON documents, of the expiries' keys and of the function
/// libraries are passed over, not read into memory, with what reading them
/// refuses refused all the same (see [`skip_value`]): a reading of a 1.2.0
/// image that misread a length does not take memory for it.
fn read_image(
    r: impl Read,
    keep: bool,
    legacy: &[usize],
    ends: &mut Vec<usize>,
    databases: usize,
) -> io::Result<(LoadedSnapshot, usize)> {
    let mut r = r;
    let mut magic = [0u8; 8];
    r.read_exact(&mut magic)?;
    // A compressed snapshot (#879): the image in it, read as it is
    // decompressed, a block at a time. It is loaded only if the container is
    // whole, every block checked and its end read, with nothing after it.
    if &magic == blocks::MAGIC {
        let read = (|| {
            let mut container = blocks::BlockReader::after_magic(&mut r)?;
            let mut inner = [0u8; 8];
            container.read_exact(&mut inner).map_err(|e| {
                if e.kind() == io::ErrorKind::UnexpectedEof {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "compressed snapshot: it holds no image",
                    )
                } else {
                    e
                }
            })?;
            if &inner != KDB_MAGIC {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "compressed snapshot: what it holds is not a KDB image (bad magic)",
                ));
            }
            let read = read_image_body(&mut container, keep, legacy, ends, databases)?;
            container.finish()?;
            Ok(read)
        })();
        return read.map_err(blocks::refusal);
    }
    if &magic == on_disk::PLACES_MAGIC {
        return Err(on_disk::needs_its_tier());
    }
    if &magic != KDB_MAGIC {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bad magic"));
    }
    read_image_body(r, keep, legacy, ends, databases)
}

/// [`read_image`] of a plain image, after its magic.
fn read_image_body(
    r: impl Read,
    keep: bool,
    legacy: &[usize],
    ends: &mut Vec<usize>,
    databases: usize,
) -> io::Result<(LoadedSnapshot, usize)> {
    let mut r = r;
    let mut keys_read = 0usize;

    let mut db_count_buf = [0u8; 4];
    r.read_exact(&mut db_count_buf)?;
    let db_count = u32::from_le_bytes(db_count_buf) as usize;

    let mut result = Vec::with_capacity(hint(db_count));
    // The first byte of what follows a database's end (the next database or
    // a section), read to see whether it is a tag.
    let mut next_byte = None;
    let mut strict = !legacy.is_empty();
    // The refusal of a key or index in a database past `databases` (#482).
    // Given once the image has been read through, sections and all: a
    // reading of a 1.2.0 image that took the empty key in the wrong place
    // can come upon a key in such a database before it fails on what it
    // misread, and has to fail on that, so that the right reading is tried.
    let mut past: Option<String> = None;
    // Whether a series has rules, and whether any names its source: decided
    // as the series are read, before keys past their time are dropped (see
    // `TsLinks`).
    let mut rules_seen = false;
    let mut source_named = false;

    let mut blessed_dbs: BlessedKeys = Vec::with_capacity(hint(db_count));
    for db in 0..db_count {
        let mut map: HashMap<Key, KiviDBValue> = HashMap::new();
        // Its keys kept out of eviction ([`TAG_BLESSED`]).
        let mut blessed_here: Vec<Key> = Vec::new();
        let last = db + 1 == db_count;
        // Whether this database's 1.2.0 empty key has been read.
        let mut legacy_read = false;

        loop {
            // Read key length — if EOF here, we're done
            let mut len_buf = [0u8; 4];
            let read = match next_byte.take() {
                Some(first) => {
                    len_buf[0] = first;
                    r.read_exact(&mut len_buf[1..])
                }
                None => r.read_exact(&mut len_buf),
            };
            match read {
                // An image that stops before a database's end marker is not a
                // whole image, loaded or verified: loading it as far as it
                // went started a server on part of the data, or none (#444).
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "the snapshot ends before its last database does: it is cut short",
                    ));
                }
                Err(e) => return Err(e),
                Ok(_) => {}
            }
            let klen = u32::from_le_bytes(len_buf);

            // TAG_EOF sentinel (key len == 0 means end of DB section), or
            // the empty key as 1.2.0 wrote it, with its tag after it.
            let mut legacy_tag = None;
            if klen == 0 {
                if !legacy_read && legacy.contains(&db) {
                    let mut tag = [0u8];
                    r.read_exact(&mut tag)?;
                    if !is_tag(tag[0]) {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "no empty key where 1.2.0 would have written one",
                        ));
                    }
                    legacy_tag = Some(tag[0]);
                } else if !legacy_read && last {
                    let mut next = [0u8];
                    match r.read_exact(&mut next) {
                        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                        Err(e) => return Err(e),
                        Ok(()) if is_tag(next[0]) => {
                            log_warn!(
                                "snapshot holds the empty key in database {db} as KiviDB 1.2.0 \
                                 wrote it, with the length that ends a database (#441): read as \
                                 the empty key"
                            );
                            legacy_tag = Some(next[0]);
                            strict = true;
                        }
                        Ok(()) => {
                            next_byte = Some(next[0]);
                            break;
                        }
                    }
                } else if !legacy_read && !last {
                    let mut next = [0u8];
                    match r.read_exact(&mut next) {
                        // Read again by the next database, which then ends
                        // where the image does.
                        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {}
                        Err(e) => return Err(e),
                        Ok(()) => {
                            if is_tag(next[0]) && ends.len() < MAX_READINGS {
                                ends.push(db);
                            }
                            next_byte = Some(next[0]);
                        }
                    }
                    break;
                } else {
                    break;
                }
                legacy_read = true;
            }
            // The empty key: no bytes follow.
            let klen = if klen == EMPTY_KEY_LEN {
                0
            } else {
                klen as usize
            };

            let kbuf = if keep {
                read_exactly(&mut r, klen)?
            } else {
                skip_exactly(&mut r, klen)?;
                Vec::new()
            };
            // Any bytes: a key need not be text.
            let key = Key::from(kbuf);

            // Read type tag
            let mut tag = [0u8];
            match legacy_tag {
                Some(legacy_tag) => tag[0] = legacy_tag,
                None => r.read_exact(&mut tag)?,
            }
            // A key kept out of eviction: the mark, then its type tag.
            let blessed = legacy_tag.is_none() && tag[0] == TAG_BLESSED;
            if blessed {
                r.read_exact(&mut tag)?;
            }

            let value = match tag[0] {
                // Not kept: passed over.
                tag if !keep && skipped(tag) => {
                    skip_value(&mut r, tag)?;
                    KiviDBValue::String(SharedBytes::from(&b""[..]))
                }
                TAG_STRING => {
                    let bytes = read_bytes(&mut r)?;
                    KiviDBValue::String(SharedBytes::from(bytes.as_slice()))
                }
                TAG_LIST => {
                    let mut count_buf = [0u8; 4];
                    r.read_exact(&mut count_buf)?;
                    let count = u32::from_le_bytes(count_buf) as usize;
                    let mut list = ListValues::builder(hint(count));
                    for _ in 0..count {
                        let item = read_bytes(&mut r)?;
                        list.push_loaded(&item)?;
                    }
                    KiviDBValue::List(Arc::new(parking_lot::RwLock::new(list.finish())))
                }
                TAG_HASH => {
                    let mut count_buf = [0u8; 4];
                    r.read_exact(&mut count_buf)?;
                    let count = u32::from_le_bytes(count_buf) as usize;
                    let mut hmap = crate::types::HashFields::with_capacity(hint(count));
                    let mut collisions = crate::hash_fields::Collisions::default();
                    for _ in 0..count {
                        let field_bytes = read_bytes(&mut r)?;
                        let field =
                            crate::hash_fields::loaded_name(&field_bytes).ok_or_else(|| {
                                io::Error::new(io::ErrorKind::InvalidData, "bad hash field")
                            })?;
                        let val = read_bytes(&mut r)?;
                        // Two spellings that stand for one field (a file no
                        // writer makes): refused, not merged into one.
                        let added = hmap.insert_loaded(&*field, &val)?;
                        if !collisions.allows(&field_bytes, &field, added) {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "duplicate hash field",
                            ));
                        }
                    }
                    KiviDBValue::Hash(crate::hash_fields::shared(hmap))
                }
                TAG_SET => {
                    let mut count_buf = [0u8; 4];
                    r.read_exact(&mut count_buf)?;
                    let count = u32::from_le_bytes(count_buf) as usize;
                    let mut hset = crate::member_set::MemberSet::with_capacity(hint(count));
                    for _ in 0..count {
                        let member = read_bytes(&mut r)?;
                        hset.insert_loaded(&member)?;
                    }
                    KiviDBValue::Set(crate::member_set::shared(hset))
                }
                TAG_SORTEDSET => {
                    let mut count_buf = [0u8; 4];
                    r.read_exact(&mut count_buf)?;
                    let count = u32::from_le_bytes(count_buf) as usize;
                    // A block laid down once if the members fit one; the
                    // table and the tree as before if not.
                    let mut ss = SortedSetInner::loader(count);
                    for _ in 0..count {
                        let member = read_bytes(&mut r)?;
                        let mut score_buf = [0u8; 8];
                        r.read_exact(&mut score_buf)?;
                        let Some(score) = zset_score(f64::from_le_bytes(score_buf)) else {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                format!("{NAN_SCORE} in key '{}'", String::from_utf8_lossy(&key)),
                            ));
                        };
                        ss.push_loaded(&member, score)?;
                    }
                    KiviDBValue::SortedSet(crate::sorted_set::shared(ss.finish()))
                }
                TAG_STREAM | TAG_STREAM_V2 | TAG_STREAM_V3 => read_stream_value(&mut r, tag[0])?,
                TAG_JSON => {
                    let json_bytes = read_bytes(&mut r)?;
                    let val: crate::json_tree::Value =
                        serde_json::from_slice(&json_bytes).unwrap_or_default();
                    if crate::commands::json::value_depth(&val) >= crate::commands::json::MAX_DEPTH
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "JSON document nested too deeply",
                        ));
                    }
                    KiviDBValue::Json(Arc::new(parking_lot::RwLock::new(val)))
                }
                TAG_TIMESERIES | TAG_TIMESERIES_V2 | TAG_TIMESERIES_V3 | TAG_TIMESERIES_V4 => {
                    let mut count_buf = [0u8; 4];
                    r.read_exact(&mut count_buf)?;
                    let count = u32::from_le_bytes(count_buf) as usize;
                    let mut ts = TsInner::new();
                    for _ in 0..count {
                        let mut ts_buf = [0u8; 8];
                        r.read_exact(&mut ts_buf)?;
                        let timestamp = u64::from_le_bytes(ts_buf);
                        let mut v_buf = [0u8; 8];
                        r.read_exact(&mut v_buf)?;
                        let value = f64::from_le_bytes(v_buf);
                        ts.samples.insert(timestamp, value);
                        ts.last_ts = Some(timestamp);
                    }
                    let mut ret_buf = [0u8; 8];
                    r.read_exact(&mut ret_buf)?;
                    ts.retention = u64::from_le_bytes(ret_buf);
                    let mut cs_buf = [0u8; 8];
                    r.read_exact(&mut cs_buf)?;
                    let chunk_size =
                        usize::try_from(u64::from_le_bytes(cs_buf)).unwrap_or(usize::MAX);
                    // 1.2.0 took any size: one it could not have written for
                    // an uncompressed series stays as it is.
                    ts.uncompressed = chunk_size % 8 == 1;
                    ts.chunk_size = chunk_size - usize::from(ts.uncompressed);
                    let mut lcount_buf = [0u8; 4];
                    r.read_exact(&mut lcount_buf)?;
                    let lcount = u32::from_le_bytes(lcount_buf) as usize;
                    for _ in 0..lcount {
                        let lk = read_bytes(&mut r)?;
                        let lv = read_bytes(&mut r)?;
                        ts.labels.insert(
                            String::from_utf8_lossy(&lk).into_owned(),
                            String::from_utf8_lossy(&lv).into_owned(),
                        );
                    }
                    if tag[0] != TAG_TIMESERIES {
                        let bad = |what: &str| {
                            io::Error::new(io::ErrorKind::InvalidData, format!("bad series {what}"))
                        };
                        let policy = read_bytes(&mut r)?;
                        ts.duplicate_policy =
                            crate::types::DuplicatePolicy::parse(&String::from_utf8_lossy(&policy))
                                .ok_or_else(|| bad("duplicate policy"))?;
                        let rules = read_u32_le(&mut r)? as usize;
                        for _ in 0..rules {
                            let dest_key =
                                crate::key_bytes::text_of(&read_bytes(&mut r)?).into_owned();
                            let aggregation = crate::types::TsAggregation::parse(
                                &String::from_utf8_lossy(&read_bytes(&mut r)?),
                            )
                            .ok_or_else(|| bad("rule aggregation"))?;
                            let bucket_duration = read_u64_le(&mut r)?;
                            let align_timestamp = read_u64_le(&mut r)?;
                            if bucket_duration == 0 {
                                return Err(bad("rule bucket duration"));
                            }
                            ts.rules.push(crate::types::CompactionRule {
                                dest_key,
                                aggregation,
                                bucket_duration,
                                align_timestamp,
                            });
                        }
                        // V4 says whether a source follows; the empty key
                        // is a source too.
                        let has_source = match tag[0] {
                            TAG_TIMESERIES_V3 => true,
                            TAG_TIMESERIES_V4 => {
                                let mut flag = [0u8];
                                r.read_exact(&mut flag)?;
                                match flag[0] {
                                    0 => false,
                                    1 => true,
                                    _ => return Err(bad("source flag")),
                                }
                            }
                            _ => false,
                        };
                        if has_source {
                            ts.source =
                                Some(crate::key_bytes::text_of(&read_bytes(&mut r)?).into_owned());
                        }
                        if tag[0] == TAG_TIMESERIES_V4 {
                            ts.ignore_max_time_diff = read_u64_le(&mut r)?;
                            let val_diff = f64::from_bits(read_u64_le(&mut r)?);
                            // As `IGNORE` takes it: not NaN, not below 0.
                            if val_diff.is_nan() || val_diff < 0.0 {
                                return Err(bad("IGNORE value difference"));
                            }
                            ts.ignore_max_val_diff = val_diff;
                        }
                    }
                    source_named |= ts.source.is_some();
                    rules_seen |= !ts.rules.is_empty();
                    KiviDBValue::TimeSeries(Arc::new(parking_lot::RwLock::new(ts)))
                }
                TAG_VECTORSET | TAG_VECTORSET_V2 => {
                    use crate::vector::quant::{Quant, StoredVector};
                    let mut dim_buf = [0u8; 4];
                    r.read_exact(&mut dim_buf)?;
                    let dim = u32::from_le_bytes(dim_buf) as usize;

                    // Read metric byte
                    let mut metric_buf = [0u8];
                    r.read_exact(&mut metric_buf)?;
                    let metric = match metric_buf[0] {
                        1 => crate::vector::DistanceMetric::L2,
                        2 => crate::vector::DistanceMetric::InnerProduct,
                        _ => crate::vector::DistanceMetric::Cosine,
                    };

                    let legacy = tag[0] == TAG_VECTORSET;
                    let quant = if legacy {
                        Quant::F32
                    } else {
                        let mut quant_buf = [0u8];
                        r.read_exact(&mut quant_buf)?;
                        Quant::from_byte(quant_buf[0]).ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidData,
                                format!("unknown vector set quantization {}", quant_buf[0]),
                            )
                        })?
                    };

                    let mut count_buf = [0u8; 4];
                    r.read_exact(&mut count_buf)?;
                    let count = u32::from_le_bytes(count_buf) as usize;

                    let mut vs = VectorSetInner::with_metric(dim, metric);
                    vs.quant = quant;
                    vs.quant_chosen = !legacy;
                    vs.entries.reserve(hint(count));

                    let f32s = |bytes: Vec<u8>| -> Box<[f32]> {
                        bytes
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|b| f32::from_le_bytes(*b))
                            .collect()
                    };
                    let read_f32 = |r: &mut _| -> io::Result<f32> {
                        let mut buf = [0u8; 4];
                        Read::read_exact(r, &mut buf)?;
                        Ok(f32::from_le_bytes(buf))
                    };

                    for _ in 0..count {
                        // Element name
                        // Any bytes, as in Redis.
                        let name = crate::key_bytes::KeyBytes::from(read_bytes(&mut r)?);

                        let vector = match quant {
                            Quant::F32 => {
                                if legacy {
                                    let mut vlen_buf = [0u8; 4];
                                    r.read_exact(&mut vlen_buf)?;
                                    let len = u32::from_le_bytes(vlen_buf) as usize;
                                    // Kernels would truncate it: refused whole, before it is read.
                                    if len != dim {
                                        return Err(io::Error::new(
                                            io::ErrorKind::InvalidData,
                                            format!(
                                                "element {:?} of a vector set has {len} \
                                                 components, not its set's {dim}",
                                                String::from_utf8_lossy(name.as_bytes()),
                                            ),
                                        ));
                                    }
                                }
                                StoredVector::F32(f32s(read_items(&mut r, dim, 4)?))
                            }
                            Quant::Q8 => {
                                let norm = read_f32(&mut r)?;
                                let range = read_f32(&mut r)?;
                                // Never written so: quantizing refuses what has no finite norm.
                                if !norm.is_finite() || !range.is_finite() {
                                    return Err(io::Error::new(
                                        io::ErrorKind::InvalidData,
                                        "a Q8 vector's norm or range is not finite",
                                    ));
                                }
                                let values = read_items(&mut r, dim, 1)?
                                    .into_iter()
                                    .map(|b| b as i8)
                                    .collect();
                                StoredVector::Q8 {
                                    norm,
                                    range,
                                    values,
                                }
                            }
                            Quant::Bin => {
                                let norm = read_f32(&mut r)?;
                                let words = crate::vector::quant::bin_words(dim);
                                let bits: Box<[u64]> = read_items(&mut r, words, 8)?
                                    .as_chunks::<8>()
                                    .0
                                    .iter()
                                    .map(|b| u64::from_le_bytes(*b))
                                    .collect();
                                // Bits past the dimension are never set when written.
                                let used = dim % 64;
                                if used != 0 && bits.last().is_some_and(|w| w >> used != 0) {
                                    return Err(io::Error::new(
                                        io::ErrorKind::InvalidData,
                                        "a BIN vector has bits set past its dimension",
                                    ));
                                }
                                StoredVector::Bin { norm, bits }
                            }
                        };

                        // Optional attrs
                        let mut has_attrs = [0u8];
                        r.read_exact(&mut has_attrs)?;
                        let attrs = if has_attrs[0] == 1 {
                            let attr_bytes = read_bytes(&mut r)?;
                            Some(String::from_utf8_lossy(&attr_bytes).into())
                        } else {
                            None
                        };

                        vs.entries.insert(
                            name,
                            VSetEntry {
                                vector: Some(vector),
                                attrs,
                            },
                        );
                    }

                    let set = Arc::new(parking_lot::RwLock::new(vs));
                    // Its graph is made from the elements, in the background
                    // (`VSIM` scans until it is): nothing of it is saved.
                    crate::vector::vset_graph::request_build(&set, &set.read());
                    KiviDBValue::VectorSet(set)
                }
                TAG_HASH_EX => {
                    let mut count_buf = [0u8; 4];
                    r.read_exact(&mut count_buf)?;
                    let count = u32::from_le_bytes(count_buf) as usize;
                    let mut hmap = crate::types::HashFields::with_capacity(hint(count));
                    let mut collisions = crate::hash_fields::Collisions::default();
                    for _ in 0..count {
                        let field_bytes = read_bytes(&mut r)?;
                        let field =
                            crate::hash_fields::loaded_name(&field_bytes).ok_or_else(|| {
                                io::Error::new(io::ErrorKind::InvalidData, "bad hash field")
                            })?;
                        let val = read_bytes(&mut r)?;
                        // Two spellings that stand for one field (a file no
                        // writer makes): refused, not merged into one.
                        let added = hmap.insert_loaded(&*field, &val)?;
                        if !collisions.allows(&field_bytes, &field, added) {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "duplicate hash field",
                            ));
                        }
                    }
                    // Expiries: each persisted Unix ms kept as it is (#594). A
                    // field whose time has passed is dropped, unless fields
                    // are held (under an AOF, or a replica's load): then it is
                    // kept with its deadline, for the `HDEL` that says it went.
                    let keep_past = crate::expiry::fields_held();
                    let mut exp_count_buf = [0u8; 4];
                    r.read_exact(&mut exp_count_buf)?;
                    let exp_count = u32::from_le_bytes(exp_count_buf) as usize;
                    let mut exps = crate::types::Expiries::with_capacity(hint(exp_count));
                    let now = crate::types::field_now();
                    for _ in 0..exp_count {
                        let field_bytes = read_bytes(&mut r)?;
                        let field =
                            crate::hash_fields::loaded_name(&field_bytes).ok_or_else(|| {
                                io::Error::new(io::ErrorKind::InvalidData, "bad expiry field")
                            })?;
                        let mut ms_buf = [0u8; 8];
                        r.read_exact(&mut ms_buf)?;
                        let abs_ms = u64::from_le_bytes(ms_buf);
                        if !crate::types::field_due(abs_ms, now)
                            || (keep_past && hmap.contains_key(&*field))
                        {
                            exps.insert(&*field, abs_ms);
                        } else {
                            hmap.remove(&*field);
                        }
                    }
                    // Made with room for every field the file names: put
                    // at the size of those that stayed.
                    let inner = crate::types::HashInner {
                        fields: hmap.into_fitting(),
                        expiries: exps,
                    };
                    KiviDBValue::HashEx(crate::hash_fields::shared_ex(inner))
                }
                TAG_SET_EX => KiviDBValue::SetEx(crate::member_set::shared_ex(read_set_ex(
                    &mut r,
                    crate::expiry::fields_held(),
                )?)),
                TAG_ARRAY => {
                    let mut count_buf = [0u8; 4];
                    r.read_exact(&mut count_buf)?;
                    let count = u32::from_le_bytes(count_buf) as usize;
                    let mut arr = crate::types::ArrayInner::new();
                    for _ in 0..count {
                        let mut idx_buf = [0u8; 8];
                        r.read_exact(&mut idx_buf)?;
                        let idx = u64::from_le_bytes(idx_buf);
                        if idx > crate::types::ARRAY_MAX_INDEX {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "array index out of range",
                            ));
                        }
                        let val = read_bytes(&mut r)?;
                        arr.set(idx, Arc::from(val.as_slice()));
                    }
                    let mut next_buf = [0u8; 8];
                    r.read_exact(&mut next_buf)?;
                    arr.next_insert = u64::from_le_bytes(next_buf);
                    let mut ring_buf = [0u8; 8];
                    r.read_exact(&mut ring_buf)?;
                    let ring = u64::from_le_bytes(ring_buf);
                    arr.ring_size = if ring == 0 { None } else { Some(ring) };
                    KiviDBValue::Array(Arc::new(parking_lot::RwLock::new(arr)))
                }
                crate::sketch::TAG_SKETCH => KiviDBValue::Sketch(Arc::new(
                    parking_lot::RwLock::new(crate::sketch::read_kdb(&mut r)?),
                )),
                unknown => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("unknown type tag {unknown}"),
                    ));
                }
            };

            // A key in a database past the server's (#482): not kept, and
            // the image refused once it is read.
            let past_databases = db >= databases;
            if past_databases && past.is_none() {
                past = database_of_snapshot(db as u64, databases, "keys").err();
            }
            keys_read += 1;
            let has_value = match &value {
                KiviDBValue::HashEx(hash) => !hash.read().is_empty(),
                KiviDBValue::SetEx(set) => !set.read().is_empty(),
                _ => true,
            };
            if keep && has_value && !past_databases {
                if blessed {
                    blessed_here.push(key.clone());
                }
                map.insert(key, value);
            }
        }

        result.push(map);
        blessed_dbs.push(blessed_here);
    }

    // ── Optional trailing sections ────────────────────────────────────────────
    // Each opens with an 8-byte magic. They are scanned rather than read in a
    // fixed order so that an image carrying a section this build does not know
    // still loads: an unrecognised magic simply ends the scan.
    //
    // An image that ends inside a section, its magic or its body, is cut
    // short, and refused on every reading (#474): loading it started a server
    // without its TTLs, its function libraries or its indexes.
    //
    // A section that is all there but cannot be used is refused too, the
    // index, HNSW graph and alias sections included (see `usable_section`).
    let mut index_schemas = Vec::new();
    // The GEOSHAPE fields given their coordinate system by the field
    // options section: (index, field).
    let mut shape_systems: Vec<(String, String)> = Vec::new();
    let mut hnsw_graphs = std::collections::HashMap::new();
    let mut dictionaries = Vec::new();
    let mut expiries: ExpiryMaps = (0..result.len()).map(|_| HashMap::new()).collect();
    let mut functions = None;
    let mut document_orders = Vec::new();
    // Whether the image says its time series links are as written, or that
    // they are undecided.
    let mut links_as_written = false;
    let mut links_undecided_here = false;
    loop {
        let mut magic = [0u8; 8];
        let from = match next_byte.take() {
            Some(first) => {
                magic[0] = first;
                1
            }
            None => 0,
        };
        if !fill_or_end(&mut r, &mut magic[from..], from > 0)? {
            break;
        }
        // A section this build does not know is passed over (below); what
        // is not a section at all is not an image this reader understands,
        // and loading what came before it would load part of one (#441).
        if !magic.starts_with(SECTION_MAGIC_PREFIX) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the image goes on past its databases with bytes that are not a section",
            ));
        }
        if &magic == KDB_INDEX_MAGIC {
            index_schemas = usable_section("index", read_index_schemas(&mut r))?;
        } else if &magic == KDB_HNSW_MAGIC {
            hnsw_graphs = usable_section("HNSW graph", read_hnsw_graphs(&mut r))?;
        } else if &magic == KDB_EXPIRY_MAGIC {
            whole_section("expiry", read_expiry_section(&mut r, &mut expiries, keep))?;
        } else if &magic == KDB_ALIAS_MAGIC {
            let aliases = usable_section("index alias", read_alias_section(&mut r))?;
            for (alias, index) in aliases {
                if let Some(schema) = index_schemas.iter_mut().find(|s| s.name == index) {
                    schema.aliases.push(alias);
                }
            }
        } else if &magic == KDB_FIELD_OPTIONS_MAGIC {
            // Not best-effort: an index that comes back without its options
            // is a different index — a TAG field split at the wrong
            // character matches different documents.
            whole_section(
                "field options",
                read_field_options_section(&mut r, &mut index_schemas, &mut shape_systems),
            )?;
        } else if &magic == KDB_SYNONYMS_MAGIC {
            dictionaries = whole_section(
                "synonyms",
                read_synonyms_section(&mut r, &mut index_schemas),
            )?;
        } else if &magic == KDB_VECTOR_TYPES_MAGIC {
            whole_section(
                "vector types",
                read_vector_types_section(&mut r, &mut index_schemas),
            )?;
        } else if &magic == KDB_FUNCTIONS_MAGIC {
            // Not best-effort: a node that comes back without its libraries
            // fails every FCALL.
            let libraries = if keep {
                read_bytes(&mut r)
            } else {
                skip_bytes(&mut r).map(|()| Vec::new())
            };
            functions = Some(whole_section("functions", libraries)?);
        } else if &magic == KDB_LANGUAGE_MAGIC {
            whole_section(
                "language",
                read_language_section(&mut r, &mut index_schemas),
            )?;
        } else if &magic == KDB_SCORE_MAGIC {
            whole_section("score", read_score_section(&mut r, &mut index_schemas))?;
        } else if &magic == KDB_NOFREQS_MAGIC {
            whole_section("NOFREQS", read_nofreqs_section(&mut r, &mut index_schemas))?;
        } else if &magic == KDB_FILTER_MAGIC {
            whole_section("FILTER", read_filter_section(&mut r, &mut index_schemas))?;
        } else if &magic == KDB_ORDER_MAGIC {
            document_orders = whole_section("document order", read_order_section(&mut r, keep))?;
        } else if &magic == KDB_TS_LINKS_MAGIC {
            links_as_written = true;
        } else if &magic == KDB_TS_UNDECIDED_MAGIC {
            links_undecided_here = true;
        } else if strict {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "an image read with 1.2.0's empty key holds a section 1.2.0 did not write",
            ));
        } else {
            break;
        }
    }

    // A key whose expiry passed while the image sat on disk (or in transit to
    // a replica) is gone, not "present without a TTL". Unless it is loaded
    // under an AOF, or by a replica (`expiry::held`): it is kept, with its
    // time, for the `DEL` that says it went, as Redis keeps it.
    let now_ms = unix_ms_now();
    let keep_past = crate::expiry::held();
    for (db, exp) in result.iter_mut().zip(expiries.iter_mut()) {
        exp.retain(|key, at_ms| {
            if !db.contains_key(key) {
                return false;
            }
            if *at_ms <= now_ms && !keep_past {
                db.remove(key);
                return false;
            }
            true
        });
    }

    // A GEOSHAPE field whose coordinate system the image does not give is
    // refused, not taken for SPHERICAL: FLAT and SPHERICAL answer queries
    // differently.
    for schema in &index_schemas {
        for field in &schema.fields {
            if matches!(field.field_type, FieldType::GeoShape { .. })
                && !shape_systems
                    .iter()
                    .any(|(index, name)| *index == schema.name && *name == field.name)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "GEOSHAPE field `{}` of index `{}` without its coordinate system",
                        field.name, schema.name
                    ),
                ));
            }
        }
    }

    // An index of a database past the server's: refused as its keys are
    // (`backfill_from_db` and the search commands take its database as one
    // the store has).
    if past.is_none()
        && let Some(schema) = index_schemas.iter().find(|s| s.db_index >= databases)
    {
        past = database_of_snapshot(
            schema.db_index as u64,
            databases,
            &format!("the index {}", schema.name),
        )
        .err();
    }
    if let Some(why) = past {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            PastDatabases(why),
        ));
    }

    Ok((
        LoadedSnapshot {
            dbs: result,
            index_schemas,
            dictionaries,
            hnsw_graphs,
            expiries,
            functions,
            document_orders,
            ts_links: if links_undecided_here || (rules_seen && !source_named && !links_as_written)
            {
                TsLinks::Undecided
            } else {
                TsLinks::AsWritten
            },
            blessed: blessed_dbs,
        },
        keys_read,
    ))
}

/// Body of the expiry section; the magic has already been consumed. With
/// `keep` unset nothing of it is kept, and its keys are passed over.
///
/// Unlike the index sections this is not best-effort: a torn expiry section
/// would silently make some keys permanent, so it fails the load instead.
fn read_expiry_section(r: &mut impl Read, expiries: &mut ExpiryMaps, keep: bool) -> io::Result<()> {
    let db_count = read_u32_le(r)? as usize;
    for db_idx in 0..db_count {
        let count = read_u32_le(r)? as usize;
        for _ in 0..count {
            if !keep {
                skip_bytes(r)?;
                read_u64_le(r)?;
                continue;
            }
            let key = Key::from(read_bytes(r)?);
            let at_ms = read_u64_le(r)?;
            if let Some(map) = expiries.get_mut(db_idx) {
                map.insert(key, at_ms);
            }
        }
    }
    Ok(())
}

/// Give the keys of `store` the times to live loaded with them (once their
/// values are in). A key that is not there is given none. Returns how many
/// were given one.
pub fn restore_expiries_into_store(expiries: ExpiryMaps, store: &store::Store) -> usize {
    let mut total = 0usize;
    for (db_idx, map) in expiries.into_iter().enumerate() {
        let Some(db) = store.get(db_idx) else {
            // A snapshot with keys past the store's databases is refused as
            // it is read (see `SNAPSHOT_DATABASES`); this says so if one
            // was not.
            if !map.is_empty() {
                log_error!(
                    "snapshot: the times to live of {} keys in database {db_idx} are dropped: \
                     the store has {} databases",
                    map.len(),
                    store.len()
                );
            }
            continue;
        };
        for (key, at_ms) in map {
            if write_lock!(store::get_shard(db, &key)).set_expires(&key, at_ms) {
                total += 1;
            }
        }
    }
    total
}

/// Keep the keys of `blessed` out of eviction in `store`, whose values are
/// in already, as `BLESS SET` does. A key that is not there (dropped as past
/// its time) is passed over. Returns how many were marked.
pub fn restore_blessed_into_store(blessed: BlessedKeys, store: &store::Store) -> usize {
    let mut total = 0usize;
    for (db_idx, keys) in blessed.into_iter().enumerate() {
        let Some(db) = store.get(db_idx) else {
            continue;
        };
        for key in keys {
            if write_lock!(store::get_shard(db, &key))
                .set_blessed(&key, true)
                .is_some()
            {
                total += 1;
            }
        }
    }
    total
}

/// Body of the index schema section; the magic has already been consumed.
fn read_index_schemas(r: &mut impl Read) -> io::Result<Vec<IndexSchema>> {
    let mut count_buf = [0u8; 4];
    r.read_exact(&mut count_buf)?;
    let count = u32::from_le_bytes(count_buf) as usize;

    let mut schemas = Vec::with_capacity(hint(count));
    for _ in 0..count {
        schemas.push(read_one_index_schema(r)?);
    }
    Ok(schemas)
}

fn read_one_index_schema(r: &mut impl Read) -> io::Result<IndexSchema> {
    let name_bytes = read_bytes(r)?;
    let name = String::from_utf8(name_bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad index name utf8"))?;

    let mut db_buf = [0u8; 4];
    r.read_exact(&mut db_buf)?;
    let db_index = u32::from_le_bytes(db_buf) as usize;

    let mut on_buf = [0u8];
    r.read_exact(&mut on_buf)?;
    let on = match on_buf[0] {
        1 => IndexOn::Json,
        _ => IndexOn::Hash,
    };

    let mut pcount_buf = [0u8; 4];
    r.read_exact(&mut pcount_buf)?;
    let pcount = u32::from_le_bytes(pcount_buf) as usize;
    let mut prefixes = Vec::with_capacity(hint(pcount));
    for _ in 0..pcount {
        let pb = read_bytes(r)?;
        prefixes.push(
            String::from_utf8(pb)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad prefix utf8"))?,
        );
    }

    let mut fcount_buf = [0u8; 4];
    r.read_exact(&mut fcount_buf)?;
    let fcount = u32::from_le_bytes(fcount_buf) as usize;
    let mut fields = Vec::with_capacity(hint(fcount));
    for _ in 0..fcount {
        let fname_bytes = read_bytes(r)?;
        let fname = String::from_utf8(fname_bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad field name utf8"))?;

        let mut type_buf = [0u8];
        r.read_exact(&mut type_buf)?;
        let field_type = match type_buf[0] {
            SCHEMA_FIELD_TAG => FieldType::Tag,
            SCHEMA_FIELD_NUMERIC => FieldType::Numeric,
            SCHEMA_FIELD_GEO => FieldType::Geo,
            // FLAT or SPHERICAL, from the field options section.
            SCHEMA_FIELD_GEOSHAPE => FieldType::GeoShape { flat: false },
            SCHEMA_FIELD_VECTOR => {
                let mut algo_buf = [0u8];
                r.read_exact(&mut algo_buf)?;
                let algo = match algo_buf[0] {
                    VECTOR_ALGO_HNSW => {
                        let mut m_buf = [0u8; 4];
                        r.read_exact(&mut m_buf)?;
                        let m = u32::from_le_bytes(m_buf) as usize;
                        let mut ef_c_buf = [0u8; 4];
                        r.read_exact(&mut ef_c_buf)?;
                        let ef_construction = u32::from_le_bytes(ef_c_buf) as usize;
                        let mut ef_r_buf = [0u8; 4];
                        r.read_exact(&mut ef_r_buf)?;
                        let ef_runtime = u32::from_le_bytes(ef_r_buf) as usize;
                        VectorAlgo::Hnsw {
                            m,
                            ef_construction,
                            ef_runtime,
                        }
                    }
                    _ => VectorAlgo::Flat,
                };
                let mut dim_buf = [0u8; 4];
                r.read_exact(&mut dim_buf)?;
                let dim = u32::from_le_bytes(dim_buf) as usize;
                let mut metric_buf = [0u8];
                r.read_exact(&mut metric_buf)?;
                let metric = match metric_buf[0] {
                    1 => DistanceMetric::L2,
                    2 => DistanceMetric::InnerProduct,
                    _ => DistanceMetric::Cosine,
                };
                FieldType::Vector {
                    algo,
                    dim,
                    metric,
                    // Set from the vector types section, if the image has one.
                    data_type: crate::vector::VectorType::Float32,
                }
            }
            _ => FieldType::Text,
        };
        fields.push(SchemaField {
            name: fname,
            field_type,
            // Filled in from the options section, if the image has one.
            options: crate::vector::FieldOptions::default(),
        });
    }

    Ok(IndexSchema {
        name,
        db_index,
        on,
        prefixes,
        fields,
        // Filled in from the alias section, if the image has one.
        aliases: Vec::new(),
        stopwords: None,
        synonyms: Default::default(),
        language: Default::default(),
        default_score: 1.0,
        score_field: None,
        nofreqs: false,
        filter: None,
    })
}

// ── HNSW graph serialisation helpers ─────────────────────────────────────────
//
// Format (after the KIVIDX1 index-schema section):
//
//   b"KIVIHN1\0"          – 8-byte magic
//   u32                   – number of (index_name, field_name, graph) triples
//   For each triple:
//     write_bytes         – index name
//     write_bytes         – field name
//     u8                  – entry point: 0=None, 1=Some
//     u32                 – entry point node id (if present)
//     u32                 – total node slots (live + tombstone)
//     For each node slot (in order):
//       u8: 0=tombstone, 1=live
//       If live:
//         write_bytes     – key
//         u32             – vector dimension (number of f32 values)
//         [f32 LE]        – vector bytes
//         u32             – number of layers in this node
//         For each layer:
//           u32           – number of neighbor IDs
//           [u32]         – neighbor IDs
//
// Old readers stop after the KIVIDX1 schema section; encountering EOF instead
// of the KIVIHN1 magic is handled by returning an empty map.

pub(crate) fn write_hnsw_graph(
    w: &mut impl Write,
    index_name: &str,
    field_name: &str,
    hnsw: &crate::vector::HnswIndex,
) -> io::Result<()> {
    write_bytes(w, index_name.as_bytes())?;
    write_bytes(w, field_name.as_bytes())?;

    // Inserts go on while the graph is written: they hold it for reading
    // too. The nodes written are those up to the count taken after the entry
    // point (so it is among them); a slot still being filled is written as a
    // tombstone, and links to nodes past the count are left out.
    let nodes = hnsw.nodes.read();
    let entry_point = *hnsw.entry_point.read();
    let count = nodes.count();

    match entry_point {
        None => w.write_all(&[0u8])?,
        Some(id) => {
            w.write_all(&[1u8])?;
            w.write_all(&(id as u32).to_le_bytes())?;
        }
    }

    w.write_all(&(count as u32).to_le_bytes())?;

    let mut links: Vec<u32> = Vec::new();
    let mut bytes: Vec<u8> = Vec::new();
    let mut saved = crate::vector::SavedLinks::default();
    for id in 0..count {
        let (node, vector) = match (nodes.get(id), hnsw.vector(id)) {
            (Some(node), Some(vector)) => (node, vector),
            _ => {
                w.write_all(&[0u8])?; // tombstone slot
                continue;
            }
        };
        w.write_all(&[1u8])?; // live node
        write_bytes(w, &crate::key_bytes::bytes_of(&node.key))?;
        // Each vector and each list of links in one write: the graph is
        // held for reading meanwhile, and a write to it waits.
        w.write_all(&(vector.len() as u32).to_le_bytes())?;
        write_le(w, vector, &mut bytes)?;
        let layers = node.layer_count();
        w.write_all(&(layers as u32).to_le_bytes())?;
        for layer in 0..layers {
            links.clear();
            hnsw.saved_links(&nodes, id, layer, count, &mut saved, &mut links);
            w.write_all(&(links.len() as u32).to_le_bytes())?;
            write_le(w, &links, &mut bytes)?;
        }
    }

    // M and ef_construction are stored after the nodes so the reader can
    // reconstruct HnswIndex without needing the schema section.
    w.write_all(&(hnsw.m as u32).to_le_bytes())?;
    w.write_all(&(hnsw.ef_construction as u32).to_le_bytes())?;

    Ok(())
}

pub(crate) fn read_hnsw_graphs(
    r: &mut impl Read,
) -> io::Result<
    std::collections::HashMap<
        String,
        std::collections::HashMap<String, std::sync::Arc<crate::vector::HnswIndex>>,
    >,
> {
    // The section magic has already been consumed by the caller's scan.
    let mut count_buf = [0u8; 4];
    r.read_exact(&mut count_buf)?;
    let count = u32::from_le_bytes(count_buf) as usize;

    let mut out: std::collections::HashMap<
        String,
        std::collections::HashMap<String, std::sync::Arc<crate::vector::HnswIndex>>,
    > = std::collections::HashMap::new();

    for _ in 0..count {
        let idx_name_bytes = read_bytes(r)?;
        let idx_name = String::from_utf8(idx_name_bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad hnsw index name"))?;
        let fld_name_bytes = read_bytes(r)?;
        let fld_name = String::from_utf8(fld_name_bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad hnsw field name"))?;

        let mut ep_flag = [0u8];
        r.read_exact(&mut ep_flag)?;
        let entry_point: Option<usize> = if ep_flag[0] == 1 {
            let mut id_buf = [0u8; 4];
            r.read_exact(&mut id_buf)?;
            Some(u32::from_le_bytes(id_buf) as usize)
        } else {
            None
        };

        let mut ncount_buf = [0u8; 4];
        r.read_exact(&mut ncount_buf)?;
        let node_count = u32::from_le_bytes(ncount_buf) as usize;

        let mut nodes: Vec<Option<crate::vector::RestoredNode>> =
            Vec::with_capacity(hint(node_count));

        for _ in 0..node_count {
            let mut live_flag = [0u8];
            r.read_exact(&mut live_flag)?;

            if live_flag[0] == 0 {
                nodes.push(None);
            } else {
                let key_bytes = read_bytes(r)?;
                let key = crate::key_bytes::text_of(&key_bytes).into_owned();

                let mut vlen_buf = [0u8; 4];
                r.read_exact(&mut vlen_buf)?;
                let vlen = u32::from_le_bytes(vlen_buf) as usize;
                let mut vector = Vec::with_capacity(hint(vlen));
                for _ in 0..vlen {
                    let mut fbuf = [0u8; 4];
                    r.read_exact(&mut fbuf)?;
                    vector.push(f32::from_le_bytes(fbuf));
                }

                let mut lcount_buf = [0u8; 4];
                r.read_exact(&mut lcount_buf)?;
                let layer_count = u32::from_le_bytes(lcount_buf) as usize;
                let mut neighbors: Vec<Vec<usize>> = Vec::with_capacity(hint(layer_count));
                for _ in 0..layer_count {
                    let mut nbcount_buf = [0u8; 4];
                    r.read_exact(&mut nbcount_buf)?;
                    let nb_count = u32::from_le_bytes(nbcount_buf) as usize;
                    let mut nb_list = Vec::with_capacity(hint(nb_count));
                    for _ in 0..nb_count {
                        let mut id_buf = [0u8; 4];
                        r.read_exact(&mut id_buf)?;
                        let nb = u32::from_le_bytes(id_buf) as usize;
                        // A neighbour outside the graph would be read out
                        // of bounds by the first search: drop it.
                        if nb < node_count {
                            nb_list.push(nb);
                        }
                    }
                    neighbors.push(nb_list);
                }

                nodes.push(Some(crate::vector::RestoredNode {
                    key,
                    vector,
                    neighbors,
                }));
            }
        }

        // We need M and ef_construction to reconstruct HnswIndex, but those
        // live in the IndexSchema. Create a placeholder with M=0 so the struct
        // fields are valid — the startup code will look up the real values from
        // the concurrently loaded schema and call HnswIndex::restore().
        // Alternatively, embed M and ef_construction in the HNSW section.
        // For simplicity, store them here.
        let mut m_buf = [0u8; 4];
        r.read_exact(&mut m_buf)?;
        let m = u32::from_le_bytes(m_buf) as usize;
        let mut efc_buf = [0u8; 4];
        r.read_exact(&mut efc_buf)?;
        let ef_construction = u32::from_le_bytes(efc_buf) as usize;

        // An entry point outside the graph, or deleted, would be read out
        // of bounds by the first search: `restore` starts from any live
        // node instead.
        let hnsw = crate::vector::HnswIndex::restore(m, ef_construction, nodes, entry_point);
        out.entry(idx_name)
            .or_default()
            .insert(fld_name, std::sync::Arc::new(hnsw));
    }

    Ok(out)
}

fn rdb_read_length(r: &mut impl Read) -> io::Result<(u64, bool)> {
    // Returns (length, is_encoded)
    // is_encoded=true means the "length" is actually an encoding type for integers
    let mut byte = [0u8];
    r.read_exact(&mut byte)?;
    let enc_type = (byte[0] & 0xC0) >> 6; // top 2 bits

    match enc_type {
        0 => Ok((byte[0] as u64 & 0x3F, false)), // 6-bit length
        1 => {
            let mut next = [0u8];
            r.read_exact(&mut next)?;
            let len = ((byte[0] as u64 & 0x3F) << 8) | next[0] as u64;
            Ok((len, false)) // 14-bit length
        }
        // RDB_32BITLEN and RDB_64BITLEN, big-endian. Every other 10xxxxxx is
        // nothing. 0x81 used to be read as a 32-bit length too, so any
        // length or number past 2^32 (a stream ID's milliseconds, a module
        // ID) misread the rest of the value (#39).
        2 => match byte[0] {
            0x80 => {
                let mut buf = [0u8; 4];
                r.read_exact(&mut buf)?;
                Ok((u32::from_be_bytes(buf) as u64, false))
            }
            0x81 => {
                let mut buf = [0u8; 8];
                r.read_exact(&mut buf)?;
                Ok((u64::from_be_bytes(buf), false))
            }
            other => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unknown RDB length encoding {other:#04x}"),
            )),
        },
        3 => Ok((byte[0] as u64 & 0x3F, true)), // special encoding
        _ => unreachable!(),
    }
}

/// A string in the RDB encoding. It takes the bytes there are; one stored
/// compressed is as long as it says, within [`lzf::longest`].
pub(crate) fn rdb_read_string(r: &mut impl Read) -> io::Result<Vec<u8>> {
    let (len, is_encoded) = rdb_read_length(r)?;

    if is_encoded {
        match len {
            0 => {
                // INT8
                let mut b = [0u8];
                r.read_exact(&mut b)?;
                return Ok((b[0] as i8).to_string().into_bytes());
            }
            1 => {
                // INT16
                let mut b = [0u8; 2];
                r.read_exact(&mut b)?;
                return Ok(i16::from_le_bytes(b).to_string().into_bytes());
            }
            2 => {
                // INT32
                let mut b = [0u8; 4];
                r.read_exact(&mut b)?;
                return Ok(i32::from_le_bytes(b).to_string().into_bytes());
            }
            3 => {
                // LZF compressed string — decompress before returning.
                // Redis uses LZF for strings longer than ~20 bytes by default,
                // so almost every real dump.rdb will have compressed strings.
                //
                // Wire format: compressed_len, original_len, compressed_bytes
                let (clen, _) = rdb_read_length(r)?;
                let (olen, _) = rdb_read_length(r)?;
                // LZF cannot grow its input much over 88 times (264 bytes from a
                // 3-byte back reference); a larger length is not LZF. Room is
                // made as the data decompresses (`lzf`).
                if olen > clen.saturating_mul(256) || olen > lzf::longest() as u64 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "LZF original length out of range",
                    ));
                }
                let compressed = read_exactly(r, usize::try_from(clen).map_err(|_| too_long())?)?;
                return lzf::decompress(&compressed, olen as usize);
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "unknown RDB string encoding",
                ));
            }
        }
    }

    // Room for the bytes as they arrive, not for whatever length is claimed.
    read_exactly(r, usize::try_from(len).map_err(|_| too_long())?)
}

fn too_long() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "RDB string length out of range")
}

/// How many databases a snapshot may have keys in, an RDB file or a KiviDB
/// image: the server's `databases`, set as it starts. A snapshot with keys
/// in a database past them is refused, naming it. An RDB file's were loaded
/// into database 0, merged with that database's keys and overwriting those
/// of the same name (#477); a KiviDB image's were dropped (#482).
pub static SNAPSHOT_DATABASES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(16);

/// The server is a cluster node, set as it starts: a snapshot may have keys
/// in database 0 only, the one database a cluster serves (`SELECT` is
/// refused there). Keys in the others were loaded where no client could
/// reach them, and slot accounting and migration never saw them (#484).
/// Redis refuses to start with them; so does KiviDB, and a replica refuses
/// such a full sync before it touches its dataset.
pub static SNAPSHOT_CLUSTER: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// What refuses a dataset with keys outside database 0 on a cluster node,
/// as Redis words it.
pub const CLUSTER_KEYS_OUTSIDE_DB0: &str =
    "can't have keys in a DB different than DB 0 when in Cluster mode";

/// How a node that refused to start for [`CLUSTER_KEYS_OUTSIDE_DB0`] is
/// brought back with its keys, which it left on disk.
pub const CLUSTER_KEYS_OUTSIDE_DB0_AT_START: &str = concat!(
    "The data on disk is kept. To recover it: start this node once without ",
    "cluster-enabled, in the same directory and with the same persistence settings; in each ",
    "database other than 0, move its keys into database 0 (SELECT n, then MOVE key 0) or ",
    "delete them (FLUSHDB); then SAVE, or BGREWRITEAOF if the AOF is on, stop it, and start ",
    "it as a cluster node again",
);

/// What a cluster replica that refused a full sync for
/// [`CLUSTER_KEYS_OUTSIDE_DB0`] asks of its master's operator.
pub const CLUSTER_KEYS_OUTSIDE_DB0_AT_SYNC: &str = concat!(
    "the master holds keys outside database 0, which a cluster node cannot serve (an older ",
    "KiviDB let MOVE, SWAPDB and COPY ... DB put them there). Move them into database 0 on ",
    "the master, or delete them: restarted once without cluster-enabled, it can reach them ",
    "(SELECT n, then MOVE key 0, or FLUSHDB). This replica syncs again on its next try",
);

/// The largest number of databases the refusal of a snapshot advises
/// starting with. A database number past it is more likely a damaged file
/// than a server to configure.
const DATABASES_ADVISED_MAX: u64 = 1 << 16;

/// `db`, if it is one of the server's databases (see
/// [`SNAPSHOT_DATABASES`]); otherwise what the refusal of the snapshot says.
fn database_of_snapshot(db: u64, databases: usize, what: &str) -> Result<usize, String> {
    match usize::try_from(db) {
        Ok(index) if index < databases => Ok(index),
        _ if SNAPSHOT_CLUSTER.load(std::sync::atomic::Ordering::Relaxed) => Err(format!(
            "{CLUSTER_KEYS_OUTSIDE_DB0}: the file has {what} in database {db}"
        )),
        _ if db < DATABASES_ADVISED_MAX => Err(format!(
            "the file has {what} in database {db}, and this server has {databases} databases: \
             start it with databases {} or more",
            db + 1
        )),
        _ => Err(format!(
            "the file has {what} in database {db}, a number more likely of a damaged file \
             than of a server's databases (this server has {databases})"
        )),
    }
}

/// The refusal of a KiviDB image with keys or an index in a database past
/// the server's. Given only for a reading that read the image whole: that
/// reading is the right one, and no other is tried.
#[derive(Debug)]
struct PastDatabases(String);

impl std::fmt::Display for PastDatabases {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PastDatabases {}

pub(crate) fn is_past_databases(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<PastDatabases>())
}

// Unused by the binary, which wants the expiries; see `write_snapshot`.
#[allow(dead_code)]
pub fn load_redis_rdb(path: &str) -> io::Result<Vec<HashMap<Key, KiviDBValue>>> {
    load_redis_rdb_with_expiry(path).map(|(dbs, _, _)| dbs)
}

/// What a Redis RDB file holds: its databases, their keys' expiries, and its
/// function libraries as a Redis `FUNCTION DUMP` payload, if it has any.
pub type RedisRdb = (Vec<HashMap<Key, KiviDBValue>>, ExpiryMaps, Option<Vec<u8>>);

/// Load a Redis RDB file, keeping each key's expiry.
///
/// [`load_redis_rdb`] parsed the expiry opcodes and threw the value away, so
/// importing a Redis dump — or full-syncing from a Redis master — made every
/// expiring key permanent. Keys already past their expiry are dropped.
pub fn load_redis_rdb_with_expiry(path: &str) -> io::Result<RedisRdb> {
    let file = File::open(path)?;
    load_redis_rdb_from(BufReader::new(file))
}

/// [`load_redis_rdb_with_expiry`] over any byte source.
///
/// Refused rather than loaded as far as it goes: a file whose version is not
/// a number, one that ends before its checksum or with the wrong one, and a
/// file of a Dragonfly snapshot in Dragonfly's own format. Each used to load,
/// often with no keys at all, and the server started on that (#444).
pub fn load_redis_rdb_from(r: impl Read) -> io::Result<RedisRdb> {
    load_redis_rdb_marked(r).map(|(rdb, _)| rdb)
}

/// [`load_redis_rdb_from`], with the keys the file keeps out of eviction
/// (Redis 8.12's `BLESS`: opcode `0xF1` before the key), for
/// [`restore_blessed_into_store`].
pub fn load_redis_rdb_marked(r: impl Read) -> io::Result<(RedisRdb, BlessedKeys)> {
    let mut r = Crc64Reader { inner: r, crc: 0 };
    let now_ms = unix_ms_now();

    // `REDIS` and a 4-digit RDB version, or `VALKEY` and a 3-digit one
    // (Valkey 9): whose numbering the type bytes below follow.
    let mut header = [0u8; 9];
    r.read_exact(&mut header)?;
    let dialect = rdb_dialect::from_header(&header)?;
    // The RDB version, for the checksum that ends a file from version 5 on.
    // A Redis one that is not a number is refused, not read as 0 (#444).
    // Dragonfly and KeyDB write RDB 9, with types and opcodes past Redis
    // 6.2's (see `rdb_extensions`).
    let version: u16 = match dialect {
        rdb_dialect::Dialect::Valkey => rdb_dialect::VALKEY_RDB_VERSION,
        rdb_dialect::Dialect::Redis => std::str::from_utf8(&header[5..])
            .ok()
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse().ok())
            .filter(|&version| version >= 1)
            .ok_or_else(|| rdb_invalid("not a Redis RDB file: its version is not a number"))?,
    };
    // A newer Redis's file may hold encodings this does not know: refused,
    // as Redis refuses a file newer than its own.
    if dialect == rdb_dialect::Dialect::Redis && version > rdb_dialect::REDIS_RDB_VERSION_MAX {
        return Err(rdb_extensions::unrepresentable(format!(
            "Redis RDB version {version} is newer than the one this server reads \
             ({}, Redis 8.12)",
            rdb_dialect::REDIS_RDB_VERSION_MAX
        )));
    }

    let mut result: Vec<HashMap<Key, KiviDBValue>> = (0..16).map(|_| HashMap::new()).collect();
    let mut expiries: ExpiryMaps = (0..16).map(|_| HashMap::new()).collect();

    let mut current_db = 0usize;
    // An expiry belongs to the key after it. Redis may write the key's idle
    // time or access frequency in between, so it waits here for the key.
    let mut pending_expiry: Option<u64> = None;
    // The search module's data is skipped with one warning per file.
    let mut warned_search = false;
    // Each function library's code, in the order the file has them.
    let mut libraries = Vec::new();
    // The key read last, while it is there: KeyDB writes the TTLs it gave
    // the key's members after it.
    let mut last_key: Option<(usize, Key)> = None;
    let mut keydb_member: Option<Vec<u8>> = None;
    // Keys Dragonfly kept from eviction (`STICK`), which load as any other.
    let mut sticky = 0usize;
    // Whether the next key is kept out of eviction (Redis 8.12's `BLESS`,
    // `RDB_OPCODE_KEY_NOEVICT`), and the keys that are, by database.
    let mut pending_blessed = false;
    let mut blessed: Vec<std::collections::HashSet<Key>> =
        (0..16).map(|_| std::collections::HashSet::new()).collect();
    // Redis 8.12's hash templates, by the id its hashes name them by.
    let mut templates = rdb_812::Templates::new();
    // What its 8.12 bitmaps and template hashes come to here, held to a
    // bound (see `rdb_812::Expansion`).
    let mut expansion = rdb_812::Expansion::new();

    loop {
        let mut type_byte = [0u8];
        r.read_exact(&mut type_byte)?;

        match type_byte[0] {
            0xFA => {
                // Aux field: metadata, skipped, but for two kinds.
                //
                // Dragonfly's own format (`.dfs`) has a file for each shard
                // and one, the summary, with none of the keys. Each is an RDB
                // file. From Dragonfly 1.32 on, each has one of these fields,
                // and its RDB files (`SAVE RDB`) have neither. Earlier ones
                // write neither anywhere: see `preload` in src/aof.rs.
                //
                // KeyDB's member TTLs (`EXPIREMEMBER`) follow their key.
                let aux_key = rdb_read_string(&mut r)?;
                let aux_val = rdb_read_string(&mut r)?;
                match aux_key.as_slice() {
                    b"shard-id" | b"shard-count" => {
                        return Err(rdb_invalid(
                            "this is one file of a Dragonfly snapshot in Dragonfly's own format \
                             (.dfs), which keeps each shard's keys in a file of its own; save one \
                             in RDB format (Dragonfly's SAVE RDB) and load that",
                        ));
                    }
                    b"keydb-subexpire-key" => keydb_member = Some(aux_val),
                    b"keydb-subexpire-when" => {
                        let member = keydb_member
                            .take()
                            .ok_or_else(|| rdb_invalid("a KeyDB member TTL without its member"))?;
                        // A key dropped as past its time takes its members'
                        // TTLs with it.
                        if let Some((db, key)) = last_key.clone()
                            && let Some(value) = result[db].get_mut(&key)
                            && rdb_extensions::apply_keydb_subexpiry(
                                value,
                                &crate::key_bytes::text_of(key.as_ref()),
                                &member,
                                &aux_val,
                            )? == rdb_extensions::SubExpiry::Emptied
                        {
                            result[db].remove(&key);
                            expiries[db].remove(&key);
                            last_key = None;
                        }
                    }
                    _ => {}
                }
            }
            0xFE => {
                // Database selector
                let (db_num, _) = rdb_read_length(&mut r)?;
                let databases = server_databases();
                current_db =
                    database_of_snapshot(db_num, databases, "keys").map_err(rdb_invalid)?;
                if current_db >= result.len() {
                    result.resize_with(current_db + 1, HashMap::new);
                    expiries.resize_with(current_db + 1, HashMap::new);
                }
            }
            0xFB => {
                // Resize DB hint (RDB v7+) — two lengths, both skippable
                let _ = rdb_read_length(&mut r)?;
                let _ = rdb_read_length(&mut r)?;
            }
            0xFF => {
                // The end, and from version 5 on, the CRC64 of everything
                // before it. A checksum of 0 is none: Redis writes that with
                // `rdbchecksum no`, and so does Dragonfly.
                if version >= 5 {
                    let sum = r.crc;
                    let mut crc = [0u8; 8];
                    r.read_exact(&mut crc).map_err(|_| {
                        rdb_invalid("the file ends before its checksum: it is cut short")
                    })?;
                    let crc = u64::from_le_bytes(crc);
                    // `rdbchecksum no` skips the check, as in Redis: a file
                    // whose only fault is its checksum can still be loaded.
                    if crc != 0 && crc != sum && rdb_checksum_checked() {
                        return Err(rdb_invalid(
                            "wrong RDB checksum: the file is damaged (to load it all the same, \
                             set rdbchecksum no in the config file)",
                        ));
                    }
                }
                break;
            }
            0xFC => {
                // Expire time in milliseconds (u64 LE), for the next key
                let mut exp_buf = [0u8; 8];
                r.read_exact(&mut exp_buf)?;
                pending_expiry = Some(u64::from_le_bytes(exp_buf));
            }
            0xFD => {
                // Expire time in seconds (u32 LE), for the next key
                let mut exp_buf = [0u8; 4];
                r.read_exact(&mut exp_buf)?;
                pending_expiry = Some(u64::from(u32::from_le_bytes(exp_buf)) * 1000);
            }
            0xF8 => {
                // The next key's idle time in seconds, written under an LRU
                // policy. Not kept: the key's access record is not set from
                // a dump yet (#71).
                let _ = rdb_read_length(&mut r)?;
            }
            0xF9 => {
                // The next key's access frequency, one byte, written under an
                // LFU policy. Not kept either.
                let mut freq = [0u8];
                r.read_exact(&mut freq)?;
            }
            0xF4 => {
                // Slot info, from a cluster node: the slot, its number of
                // keys and of keys with a TTL. Redis skips it outside cluster
                // mode, and the keys say which slot they are in anyway.
                for _ in 0..3 {
                    let _ = rdb_read_length(&mut r)?;
                }
            }
            0xF7 => rdb_skip_module_aux(&mut r, &mut warned_search)?,
            // Valkey's RDB_OPCODE_SLOT_IMPORT, a slot migration in progress.
            0xF3 if dialect == rdb_dialect::Dialect::Valkey => {
                return Err(rdb_dialect::refuse_slot_import(&mut r));
            }
            // Dragonfly's RDB_OPCODE_DF_MASK: the next key's flags.
            0xDC if version <= 11 => {
                if rdb_extensions::read_dragonfly_mask(&mut r)? {
                    sticky += 1;
                }
            }
            opcode if rdb_extensions::is_dragonfly_opcode(version, opcode) => {
                return Err(rdb_extensions::refuse_dragonfly_opcode(opcode));
            }
            // A function library (`FUNCTION2`): its code.
            0xF5 => libraries.push(rdb_read_string(&mut r)?),
            // Redis 8.12's `RDB_OPCODE_KEY_NOEVICT`, from RDB 16 on: the next
            // key is kept out of eviction (`BLESS`). Nothing follows it.
            0xF1 if dialect == rdb_dialect::Dialect::Redis && rdb_812::written(version) => {
                pending_blessed = true;
            }
            // Redis 8.12's RDB_OPCODE_HASH_TEMPLATE: one hash template.
            0xF2 if dialect == rdb_dialect::Dialect::Redis && rdb_812::written(version) => {
                rdb_812::read_template(&mut r, &mut templates)?;
            }
            // Every other opcode from 0xF0 up is refused by what it is, not
            // read as a key's type.
            // Those it names are refused for what they are: a replica
            // asking again would be sent the same (#483).
            opcode @ (0xF2 | 0xF3 | 0xF6) => {
                return Err(rdb_extensions::unrepresentable(match opcode {
                    0xF2 => format!(
                        "opcode 0xF2 (a hash template, which Redis writes from RDB version {} \
                         on) in a file of {}",
                        rdb_812::FIRST_VERSION,
                        match dialect {
                            rdb_dialect::Dialect::Valkey => "Valkey's format".to_string(),
                            rdb_dialect::Dialect::Redis => format!("RDB version {version}"),
                        }
                    ),
                    0xF3 => "module key metadata (opcode 0xF3) is not supported".to_string(),
                    0xF6 => "function libraries in Redis 7.0's pre-release format \
                             (opcode 0xF6) are not supported"
                        .to_string(),
                    _ => unreachable!(),
                }));
            }
            opcode @ 0xF0..=0xF6 => {
                return Err(rdb_invalid(format!("unknown opcode {opcode:#04x}")));
            }
            type_id => {
                // A key: type byte already consumed
                let key_bytes = rdb_read_string(&mut r)?;
                // As the bytes they are: two keys that are not text used
                // to become one (#446).
                let key = Key::from(key_bytes);
                let expiry_ms = pending_expiry.take();
                let marked = std::mem::take(&mut pending_blessed);
                let value = if rdb_extensions::is_dragonfly_type(version, type_id) {
                    let name = crate::key_bytes::text_of(key.as_ref());
                    rdb_extensions::read_dragonfly_value(&mut r, Some(&name), type_id)?
                } else if type_id == 64 && version <= 11 {
                    return Err(rdb_extensions::refuse_keydb_cron(
                        &crate::key_bytes::text_of(key.as_ref()),
                    ));
                } else if dialect == rdb_dialect::Dialect::Redis
                    && let Some(why) = rdb_812::refuse_type(type_id, version)
                {
                    // Refused for what the file holds: a replica asking
                    // again would be sent the same (#483).
                    return Err(rdb_extensions::unrepresentable(format!(
                        "the key {}: {why}",
                        crate::key_bytes::text_of(key.as_ref())
                    )));
                } else if dialect == rdb_dialect::Dialect::Redis && type_id == 33 {
                    // A Redis 8.12 bitmap, named should it be too long.
                    let name = crate::key_bytes::text_of(key.as_ref());
                    Some(rdb_812::read_bitmap(
                        &mut r,
                        Some(&name),
                        Some(&mut expansion),
                    )?)
                } else if dialect == rdb_dialect::Dialect::Redis && matches!(type_id, 30 | 32) {
                    // A Redis 8.12 hash that names one of the file's templates.
                    let name = crate::key_bytes::text_of(key.as_ref());
                    Some(rdb_812::read_template_hash_ref(
                        &mut r,
                        type_id,
                        &templates,
                        &name,
                        &mut expansion,
                    )?)
                } else {
                    rdb_dialect::read_value(&mut r, type_id, dialect)?
                };
                last_key = None;
                // The key's mark, if it is kept, as a later entry for the
                // same key replaces the earlier one's.
                if value.is_some() {
                    if current_db >= blessed.len() {
                        blessed.resize_with(current_db + 1, std::collections::HashSet::new);
                    }
                    if marked {
                        blessed[current_db].insert(key.clone());
                    } else {
                        blessed[current_db].remove(&key);
                    }
                }
                if let Some(val) = value {
                    match expiry_ms {
                        // Already past its expiry: dropped. Not by a replica,
                        // or under an AOF (see `load_snapshot_from`).
                        Some(ms) if ms <= now_ms && !crate::expiry::held() => {}
                        Some(ms) => {
                            expiries[current_db].insert(key.clone(), ms);
                            result[current_db].insert(key.clone(), val);
                            last_key = Some((current_db, key));
                        }
                        None => {
                            // A plain entry replaces any earlier one for this
                            // key, including that entry's expiry.
                            expiries[current_db].remove(&key);
                            result[current_db].insert(key.clone(), val);
                            last_key = Some((current_db, key));
                        }
                    }
                }
            }
        }
    }

    if sticky > 0 {
        log_warn!(
            "RDB: {sticky} keys were sticky in Dragonfly (STICK, never evicted): KiviDB has no \
             such flag, and they load as any other key"
        );
    }
    // Only the marked keys that were kept: not one dropped as past its
    // time, or emptied of its members.
    let blessed: BlessedKeys = blessed
        .into_iter()
        .enumerate()
        .map(|(db, keys)| {
            keys.into_iter()
                .filter(|key| result.get(db).is_some_and(|map| map.contains_key(key)))
                .collect()
        })
        .collect();
    Ok(((result, expiries, redis_function_dump(&libraries)), blessed))
}

/// Whether an RDB file's checksum is checked as it is loaded: unless
/// `rdbchecksum no` is set, as in Redis.
fn rdb_checksum_checked() -> bool {
    crate::commands::server::remembered_config("rdbchecksum").as_deref() != Some("no")
}

/// Whether the RDB file at `path` was written by Dragonfly, by its aux
/// fields: `df-ver`, or, before Dragonfly wrote that, `redis-ver
/// 999.999.999`. Only the fields at the start of the file are read.
pub fn rdb_written_by_dragonfly(path: &str) -> io::Result<bool> {
    let mut r = BufReader::new(File::open(path)?);
    let mut magic = [0u8; 9];
    r.read_exact(&mut magic)?;
    if &magic[..5] != b"REDIS" {
        return Ok(false);
    }
    loop {
        let mut opcode = [0u8];
        if r.read_exact(&mut opcode).is_err() || opcode[0] != 0xFA {
            return Ok(false);
        }
        let key = rdb_read_string(&mut r)?;
        let value = rdb_read_string(&mut r)?;
        if key == b"df-ver" || (key == b"redis-ver" && value == b"999.999.999") {
            return Ok(true);
        }
    }
}

/// The `ctime` aux field of the RDB file at `path`: the second, by the clock
/// of the machine that wrote it, at which its save began. `None` for a file
/// that has none. Only the fields at the start of the file are read.
pub fn rdb_ctime(path: &str) -> io::Result<Option<u64>> {
    let mut r = BufReader::new(File::open(path)?);
    let mut magic = [0u8; 9];
    r.read_exact(&mut magic)?;
    if !is_rdb_header(&magic[..6]) {
        return Ok(None);
    }
    loop {
        let mut opcode = [0u8];
        if r.read_exact(&mut opcode).is_err() || opcode[0] != 0xFA {
            return Ok(None);
        }
        let key = rdb_read_string(&mut r)?;
        let value = rdb_read_string(&mut r)?;
        if key == b"ctime" {
            return Ok(std::str::from_utf8(&value)
                .ok()
                .and_then(|v| v.parse().ok()));
        }
    }
}

/// Redis's CRC64 ([`redis_crc64`]) a byte at a time, from a table.
const REDIS_CRC64_TABLE: [u64; 256] = {
    const POLY: u64 = 0x95ac_9329_ac4b_c9b5;
    let mut table = [0u64; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u64;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ POLY
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// [`redis_crc64`] of `data`, carried on from `crc`, the sum of what came
/// before it.
fn redis_crc64_update(mut crc: u64, data: &[u8]) -> u64 {
    for &byte in data {
        crc = REDIS_CRC64_TABLE[((crc ^ u64::from(byte)) & 0xff) as usize] ^ (crc >> 8);
    }
    crc
}

/// Whether an RDB payload held whole in memory (a full sync's) ends with a
/// checksum, and whether it is the right one: `None` for one that has none
/// (an RDB version before 5, or a checksum of 0, as `rdbchecksum no` and
/// Dragonfly write). A payload refused with a right checksum is what its
/// master meant to send, not one damaged on the way (#483).
pub fn rdb_payload_checksum(payload: &[u8]) -> Option<bool> {
    let version_has_one = payload.starts_with(b"VALKEY")
        || (payload.starts_with(b"REDIS")
            && payload
                .get(5..9)
                .and_then(|v| std::str::from_utf8(v).ok())
                .and_then(|v| v.parse::<u16>().ok())
                .is_some_and(|version| version >= 5));
    if !version_has_one || payload.len() < 9 + 1 + 8 {
        return None;
    }
    let (body, sum) = payload.split_at(payload.len() - 8);
    let sum = u64::from_le_bytes(sum.try_into().ok()?);
    if sum == 0 {
        return None;
    }
    Some(redis_crc64_update(0, body) == sum)
}

/// A reader that sums what is read through it with Redis's CRC64: what an
/// RDB file's checksum is checked against.
struct Crc64Reader<R> {
    inner: R,
    crc: u64,
}

impl<R: Read> Read for Crc64Reader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.crc = redis_crc64_update(self.crc, &buf[..n]);
        Ok(n)
    }
}

/// Function libraries' code as Redis's `FUNCTION DUMP` lays it out: the
/// `FUNCTION2` opcode and an RDB string for each, then an RDB version and a
/// CRC64. That is what `FUNCTION RESTORE` takes from Redis, so the server
/// loads a file's libraries the same way. `None` when there are none.
fn redis_function_dump(libraries: &[Vec<u8>]) -> Option<Vec<u8>> {
    if libraries.is_empty() {
        return None;
    }
    let mut payload = Vec::new();
    for code in libraries {
        payload.push(0xF5);
        rdb_write_length(&mut payload, code.len());
        payload.extend_from_slice(code);
    }
    payload.extend_from_slice(&REDIS_FUNCTION_DUMP_VERSION.to_le_bytes());
    let crc = redis_crc64(&payload);
    payload.extend_from_slice(&crc.to_le_bytes());
    Some(payload)
}

/// The RDB version the libraries' payload of [`redis_function_dump`] is
/// sealed with: Redis 8.10's. It is written into snapshots and the full
/// syncs a node sends, which earlier KiviDB versions read, so it stays fixed
/// whatever newer versions are read.
const REDIS_FUNCTION_DUMP_VERSION: u16 = 15;

/// A length as an RDB writes one (`rdbSaveLen`).
fn rdb_write_length(out: &mut Vec<u8>, len: usize) {
    match len {
        0..=0x3F => out.push(len as u8),
        0x40..=0x3FFF => out.extend_from_slice(&[0x40 | (len >> 8) as u8, len as u8]),
        _ => match u32::try_from(len) {
            Ok(len) => {
                out.push(0x80);
                out.extend_from_slice(&len.to_be_bytes());
            }
            Err(_) => {
                out.push(0x81);
                out.extend_from_slice(&(len as u64).to_be_bytes());
            }
        },
    }
}

fn rdb_read_value(r: &mut impl Read, type_id: u8) -> io::Result<Option<KiviDBValue>> {
    match type_id {
        0 => {
            // String
            let bytes = rdb_read_string(r)?;
            Ok(Some(KiviDBValue::String(SharedBytes::from(
                bytes.as_slice(),
            ))))
        }
        1 => {
            // Linked list (RDB v7 and earlier) or quicklist
            let (count, _) = rdb_read_length(r)?;
            let mut list = ListValues::builder(hint(count as usize));
            for _ in 0..count {
                let item = rdb_read_string(r)?;
                list.push_loaded(&item)?;
            }
            Ok(Some(KiviDBValue::List(Arc::new(parking_lot::RwLock::new(
                list.finish(),
            )))))
        }
        2 => {
            // Set (hashtable encoding)
            let (count, _) = rdb_read_length(r)?;
            let mut set = crate::member_set::MemberSet::with_capacity(hint(count as usize));
            for _ in 0..count {
                let member = rdb_read_string(r)?;
                set.insert_loaded(&member)?;
            }
            Ok(Some(KiviDBValue::Set(crate::member_set::shared(set))))
        }
        3 => {
            // Sorted set v1 (score as double string)
            let (count, _) = rdb_read_length(r)?;
            let mut ss = SortedSetInner::loader(hint(count as usize));
            for _ in 0..count {
                let member = rdb_read_string(r)?;
                let score = zset_score_or_error(rdb_read_double_v1(r)?)?;
                ss.push_loaded(&member, score)?;
            }
            Ok(Some(KiviDBValue::SortedSet(crate::sorted_set::shared(
                ss.finish(),
            ))))
        }
        4 => {
            // Hash (hashtable encoding)
            let (count, _) = rdb_read_length(r)?;
            let mut hmap = crate::types::HashFields::with_capacity(hint(count as usize));
            for _ in 0..count {
                let field = rdb_read_string(r)?;
                let val = rdb_read_string(r)?;
                hmap.insert_loaded(&field, &val)?;
            }
            Ok(Some(KiviDBValue::Hash(crate::hash_fields::shared(hmap))))
        }
        5 => {
            // Sorted set v2 (score as binary double)
            let (count, _) = rdb_read_length(r)?;
            let mut ss = SortedSetInner::loader(hint(count as usize));
            for _ in 0..count {
                let member = rdb_read_string(r)?;
                let mut score_buf = [0u8; 8];
                r.read_exact(&mut score_buf)?;
                let score = zset_score_or_error(f64::from_le_bytes(score_buf))?;
                ss.push_loaded(&member, score)?;
            }
            Ok(Some(KiviDBValue::SortedSet(crate::sorted_set::shared(
                ss.finish(),
            ))))
        }
        // The numbers are Redis's (`RDB_TYPE_*` in rdb.h). Up to 1.1.0 most
        // of the compact encodings were filed under the wrong ones, so a
        // `dump.rdb` or a `DUMP` payload from Redis 6 or 7 holding lists,
        // small hashes or small sets did not load (#39).
        10 => {
            // RDB_TYPE_LIST_ZIPLIST (Redis 2.6 to 3.0): one ziplist.
            let blob = rdb_read_string(r)?;
            let mut deque = VecDeque::new();
            rdb_decode_ziplist_into_list(&blob, &mut deque);
            Ok(Some(KiviDBValue::List(Arc::new(parking_lot::RwLock::new(
                ListValues::from_loaded(deque)?,
            )))))
        }
        11 => {
            // RDB_TYPE_SET_INTSET: a set of integers, one blob of a header
            // and the sorted values.
            let blob = rdb_read_string(r)?;
            let mut set = crate::member_set::MemberSet::new();
            if blob.len() >= 8 {
                let encoding = u32::from_le_bytes(blob[0..4].try_into().unwrap_or([0; 4]));
                let length = u32::from_le_bytes(blob[4..8].try_into().unwrap_or([0; 4])) as usize;
                let int_size = match encoding {
                    2 => 2usize,
                    4 => 4usize,
                    8 => 8usize,
                    _ => 8,
                };
                let data = &blob[8..];
                for i in 0..length {
                    let start = i * int_size;
                    let end = start + int_size;
                    if end > data.len() {
                        break;
                    }
                    let val: i64 =
                        match int_size {
                            2 => i16::from_le_bytes(data[start..end].try_into().unwrap_or([0; 2]))
                                as i64,
                            4 => i32::from_le_bytes(data[start..end].try_into().unwrap_or([0; 4]))
                                as i64,
                            8 => i64::from_le_bytes(data[start..end].try_into().unwrap_or([0; 8])),
                            _ => 0,
                        };
                    set.insert_bytes(crate::member_set::IntText::new(val).as_bytes());
                }
            }
            Ok(Some(KiviDBValue::Set(crate::member_set::shared(set))))
        }
        12 => {
            // RDB_TYPE_ZSET_ZIPLIST (Redis up to 6.2): member, score, member,
            // score..., the scores as text.
            let blob = rdb_read_string(r)?;
            let mut deque = VecDeque::new();
            rdb_decode_ziplist_into_list(&blob, &mut deque);
            let mut ss = SortedSetInner::loader(deque.len() / 2);
            let mut iter = deque.into_iter();
            while let (Some(member), Some(score_bytes)) = (iter.next(), iter.next()) {
                let score: f64 = std::str::from_utf8(&score_bytes)
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "bad ziplist zset score")
                    })?;
                let score = zset_score_or_error(score)?;
                ss.push_loaded(&member, score)?;
            }
            Ok(Some(KiviDBValue::SortedSet(crate::sorted_set::shared(
                ss.finish(),
            ))))
        }
        13 => {
            // RDB_TYPE_HASH_ZIPLIST (Redis up to 6.2): field, value, ...
            let blob = rdb_read_string(r)?;
            let mut deque = VecDeque::new();
            rdb_decode_ziplist_into_list(&blob, &mut deque);
            // Decoded already: the count is what is there.
            let mut hmap = crate::types::HashFields::with_capacity(deque.len() / 2);
            let mut iter = deque.into_iter();
            while let (Some(field), Some(val)) = (iter.next(), iter.next()) {
                hmap.insert_owned(field, val);
            }
            Ok(Some(KiviDBValue::Hash(crate::hash_fields::shared(hmap))))
        }
        14 => {
            // RDB_TYPE_LIST_QUICKLIST (Redis 3.2 to 6.2): a count of nodes,
            // each one ziplist.
            let (node_count, _) = rdb_read_length(r)?;
            let mut deque = VecDeque::new();
            for _ in 0..node_count {
                let blob = rdb_read_string(r)?;
                rdb_decode_ziplist_into_list(&blob, &mut deque);
            }
            Ok(Some(KiviDBValue::List(Arc::new(parking_lot::RwLock::new(
                ListValues::from_loaded(deque)?,
            )))))
        }
        16 => {
            // RDB_TYPE_HASH_LISTPACK (Redis 7.0+).
            let blob = rdb_read_string(r)?;
            let hmap = rdb_decode_listpack_into_hash(&blob)?;
            Ok(Some(KiviDBValue::Hash(crate::hash_fields::shared(hmap))))
        }
        17 => {
            // RDB_TYPE_ZSET_LISTPACK (Redis 7.0+).
            let blob = rdb_read_string(r)?;
            let ss = rdb_decode_listpack_into_zset(&blob)?;
            Ok(Some(KiviDBValue::SortedSet(crate::sorted_set::shared(ss))))
        }
        18 => {
            // RDB_TYPE_LIST_QUICKLIST_2 (Redis 7.0+): a count of nodes, each
            // its container (1 a plain element, 2 a listpack) and then its
            // bytes, in that order.
            let (node_count, _) = rdb_read_length(r)?;
            let mut deque = VecDeque::new();
            for _ in 0..node_count {
                let (container, _) = rdb_read_length(r)?;
                let blob = rdb_read_string(r)?;
                match container {
                    1 => deque.push_back(Arc::from(blob.as_slice())),
                    2 => rdb_decode_listpack_into_list(&blob, &mut deque)?,
                    other => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("unknown quicklist container {other}"),
                        ));
                    }
                }
            }
            Ok(Some(KiviDBValue::List(Arc::new(parking_lot::RwLock::new(
                ListValues::from_loaded(deque)?,
            )))))
        }
        20 => {
            // RDB_TYPE_SET_LISTPACK (Redis 7.2+).
            let blob = rdb_read_string(r)?;
            let mut set = crate::member_set::MemberSet::new();
            let mut deque = VecDeque::new();
            rdb_decode_listpack_into_list(&blob, &mut deque)?;
            for item in deque {
                set.insert(item);
            }
            Ok(Some(KiviDBValue::Set(crate::member_set::shared(set))))
        }
        // RDB_TYPE_STREAM_LISTPACKS, _2 (Redis 7.0), _3 (7.2), _4 (8.6) and
        // _5 (8.10).
        15 | 19 | 21 | 26 | 27 => rdb_read_stream(r, type_id).map(Some),
        // RDB_TYPE_HASH_METADATA and RDB_TYPE_HASH_LISTPACK_EX (Redis 7.4+):
        // hashes whose fields have their own TTLs.
        24 | 25 => rdb_read_hash_with_ttls(r, type_id).map(Some),
        // RDB_TYPE_MODULE_2: a module's value. RedisJSON's is read.
        7 => rdb_read_module_value(r).map(Some),
        // Redis 8.12's sets whose members have their own TTLs.
        34 | 35 => rdb_read_set_with_ttls(r, type_id),
        // Redis 8.12's bitmap, its array, and its hashes in template form
        // with their names inline (a `DUMP` payload).
        33 => rdb_812::read_bitmap(r, None, None).map(Some),
        28 => rdb_812::read_array(r).map(Some),
        29 | 31 => rdb_812::read_template_hash(r, type_id).map(Some),
        // The forms that name a file's template: never in a `DUMP` payload,
        // and read with the file's templates where they belong.
        30 | 32 => Err(rdb_invalid(
            "a hash that names a template of the file it came from, outside that file",
        )),
        unknown => {
            // Unknown type — we can't skip because we don't know the length.
            // Log and return an error. The caller can decide to abort or ignore.
            // A type of a newer release, as a rule: refused for what it is
            // (#483). A damaged payload can show one too; a replica tells
            // the two apart by the payload's checksum.
            log_warn!("RDB: unknown type byte {unknown:#04x} — stopping load");
            Err(rdb_extensions::unrepresentable(format_args!(
                "unsupported RDB type {unknown}"
            )))
        }
    }
}

fn rdb_invalid(what: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("RDB: {what}"))
}

/// A length as an RDB writes one, not an integer encoding.
pub(crate) fn rdb_read_plain_length(r: &mut impl Read) -> io::Result<u64> {
    match rdb_read_length(r)? {
        (n, false) => Ok(n),
        (_, true) => Err(rdb_invalid("an encoded integer where a length belongs")),
    }
}

/// A time in milliseconds, as `rdbSaveMillisecondTime` writes it: 8 bytes,
/// little-endian, signed (-1 for "never").
fn rdb_read_millisecond_time(r: &mut impl Read) -> io::Result<i64> {
    let mut buf = [0u8; 8];
    r.read_exact(&mut buf)?;
    Ok(i64::from_le_bytes(buf))
}

/// A stream ID as Redis stores one raw (a radix-tree key, a PEL entry): the
/// milliseconds and the sequence, 8 bytes each, big-endian.
fn raw_stream_id(raw: &[u8]) -> Option<crate::types::StreamId> {
    let raw: &[u8; 16] = raw.try_into().ok()?;
    Some(crate::types::StreamId {
        ms: u64::from_be_bytes(raw[..8].try_into().unwrap()),
        seq: u64::from_be_bytes(raw[8..].try_into().unwrap()),
    })
}

fn rdb_read_raw_stream_id(r: &mut impl Read) -> io::Result<crate::types::StreamId> {
    let mut raw = [0u8; 16];
    r.read_exact(&mut raw)?;
    Ok(raw_stream_id(&raw).unwrap())
}

fn rdb_read_stream_id(r: &mut impl Read) -> io::Result<crate::types::StreamId> {
    Ok(crate::types::StreamId {
        ms: rdb_read_plain_length(r)?,
        seq: rdb_read_plain_length(r)?,
    })
}

/// The elements of a listpack, one at a time.
struct LpCursor<'a>(std::slice::Iter<'a, Vec<u8>>);

impl<'a> LpCursor<'a> {
    fn bytes(&mut self) -> io::Result<&'a [u8]> {
        self.0
            .next()
            .map(Vec::as_slice)
            .ok_or_else(|| rdb_invalid("listpack ends too soon"))
    }

    fn int(&mut self) -> io::Result<i64> {
        std::str::from_utf8(self.bytes()?)
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| rdb_invalid("listpack element is not an integer"))
    }

    fn count(&mut self) -> io::Result<u64> {
        u64::try_from(self.int()?).map_err(|_| rdb_invalid("negative count in a listpack"))
    }

    fn is_empty(&self) -> bool {
        self.0.len() == 0
    }
}

/// A stream (`rdbLoadObject`'s stream branch, Redis 5 to 8.10).
///
/// Its entries are in listpacks keyed by a master ID. Each listpack opens
/// with a master entry, `count | deleted | n | field_1 ... field_n | 0`, and
/// every entry after it is `flags | ms - master ms | seq - master seq` (signed), then
/// either its values alone (flag SAMEFIELDS: the master's field names) or
/// `n | field | value ...`, then the number of elements it took (read
/// right to left). Deleted entries stay in the listpack, flagged.
///
/// After the listpacks: the length, the last ID, then (type 19 on) the first
/// ID, the largest deleted ID and the number of entries ever added. Then the
/// consumer groups, each with its last-delivered ID, (type 19 on) its
/// entries read, its pending entries (raw ID, delivery time, count), and its
/// consumers (name, seen time, (type 21 on) active time, and the IDs of the
/// pending entries it owns). Type 27 adds, per group, the IDs of the pending
/// entries `XNACK` released: owned by no consumer, as KiviDB keeps those.
/// Type 26 on ends with idempotent production: duration, size, and for each
/// producer its idempotent IDs and the entries they made, then two counters.
fn rdb_read_stream(r: &mut impl Read, type_id: u8) -> io::Result<KiviDBValue> {
    use crate::types::{ConsumerGroup, IdmpRecord, ProducerIdmp, StreamInner};
    const DELETED: i64 = 1;
    const SAMEFIELDS: i64 = 2;

    let mut stream = StreamInner::new();
    let mut entries = crate::types::LoadedEntries::new();
    for _ in 0..rdb_read_plain_length(r)? {
        let master = raw_stream_id(&rdb_read_string(r)?)
            .ok_or_else(|| rdb_invalid("stream node key is not a stream ID"))?;
        let elements = lp_elements(&rdb_read_string(r)?)?;
        let mut lp = LpCursor(elements.iter());
        let live = lp.count()?;
        let deleted = lp.count()?;
        let master_fields: Vec<&[u8]> = (0..lp.count()?)
            .map(|_| lp.bytes())
            .collect::<io::Result<_>>()?;
        if lp.int()? != 0 {
            return Err(rdb_invalid("stream master entry is not closed by 0"));
        }
        let (mut seen_live, mut seen_deleted) = (0u64, 0u64);
        while !lp.is_empty() {
            let flags = lp.int()?;
            // Signed differences: an entry's sequence is often below the
            // master's (`5-3`, then `6-0`), so `seq - master seq` is negative.
            let offset =
                |base: u64, diff: i64| u64::try_from(i128::from(base) + i128::from(diff)).ok();
            let ms = offset(master.ms, lp.int()?);
            let seq = offset(master.seq, lp.int()?);
            let (Some(ms), Some(seq)) = (ms, seq) else {
                return Err(rdb_invalid("stream entry ID out of range"));
            };
            let fields: Vec<(&[u8], &[u8])> = if flags & SAMEFIELDS != 0 {
                master_fields
                    .iter()
                    .map(|&field| Ok((field, lp.bytes()?)))
                    .collect::<io::Result<_>>()?
            } else {
                (0..lp.count()?)
                    .map(|_| Ok((lp.bytes()?, lp.bytes()?)))
                    .collect::<io::Result<_>>()?
            };
            lp.int()?; // how many elements the entry took
            if flags & DELETED != 0 {
                seen_deleted += 1;
            } else {
                seen_live += 1;
                if !crate::types::StreamEntries::fits(&fields) {
                    return Err(rdb_invalid("stream entry's field names are too large"));
                }
                entries.insert(crate::types::StreamId { ms, seq }, &fields);
            }
        }
        if (seen_live, seen_deleted) != (live, deleted) {
            return Err(rdb_invalid(
                "stream node's entry counts do not match its entries",
            ));
        }
    }
    stream.entries = entries.finish();

    let length = rdb_read_plain_length(r)?;
    stream.last_id = rdb_read_stream_id(r)?;
    if type_id >= 19 {
        rdb_read_stream_id(r)?; // the first ID: KiviDB has its entries
        stream.max_deleted_id = rdb_read_stream_id(r)?;
        stream.entries_added = rdb_read_plain_length(r)?;
    } else {
        stream.entries_added = length;
    }
    if length != stream.entries.len() as u64 {
        return Err(rdb_invalid("stream length does not match its entries"));
    }

    for _ in 0..rdb_read_plain_length(r)? {
        // Any bytes, as Redis keeps them.
        let name = crate::types::StreamName::from(rdb_read_string(r)?);
        let last_id = rdb_read_stream_id(r)?;
        let entries_read = if type_id >= 19 {
            rdb_read_plain_length(r)?
        } else {
            estimated_entries_read(&stream, &last_id)
        };
        let mut group = ConsumerGroup {
            name: name.clone(),
            last_id,
            // A group whose count Redis does not know saves -1, which reads
            // back as KiviDB's "not known". Before type 19 there is none, and
            // Redis estimates it from the group's last ID, as this does.
            entries_read,
            pel: Default::default(),
            consumers: Default::default(),
            active: Default::default(),
        };
        for _ in 0..rdb_read_plain_length(r)? {
            let id = rdb_read_raw_stream_id(r)?;
            let delivered_at = rdb_read_millisecond_time(r)?.max(0) as u64;
            let delivery_count = rdb_read_plain_length(r)?;
            if group.pel.contains_key(&id) {
                return Err(rdb_invalid("a pending entry is listed twice"));
            }
            // Owned by no one until a consumer below claims it.
            group.pel.insert_released(id, delivered_at, delivery_count);
        }
        for _ in 0..rdb_read_plain_length(r)? {
            let consumer = crate::types::StreamName::from(rdb_read_string(r)?);
            let seen = rdb_read_millisecond_time(r)?;
            let active = if type_id >= 21 {
                rdb_read_millisecond_time(r)?
            } else {
                seen
            };
            group.consumers.insert(consumer.clone(), seen.max(0) as u64);
            // -1: never handed an entry.
            if active > 0 {
                group.active.insert(consumer.clone(), active as u64);
            }
            for _ in 0..rdb_read_plain_length(r)? {
                let id = rdb_read_raw_stream_id(r)?;
                match group.pel.get(&id) {
                    Some(entry) if entry.is_released() => {
                        group.pel.assign(&id, &consumer);
                    }
                    _ => return Err(rdb_invalid("a consumer owns an entry the group does not")),
                }
            }
        }
        if type_id >= 27 {
            for _ in 0..rdb_read_plain_length(r)? {
                let id = rdb_read_raw_stream_id(r)?;
                match group.pel.get_mut(&id) {
                    Some(entry) if entry.is_released() => entry.delivered_at = 0,
                    _ => return Err(rdb_invalid("a released entry is owned or not pending")),
                }
            }
        }
        stream.groups.insert(name, group);
    }

    if type_id >= 26 {
        stream.idmp.duration_secs = Some(rdb_read_plain_length(r)?);
        stream.idmp.maxsize = Some(rdb_read_plain_length(r)?);
        for _ in 0..rdb_read_plain_length(r)? {
            let producer: Arc<[u8]> = Arc::from(rdb_read_string(r)?.as_slice());
            let mut state = ProducerIdmp::default();
            for _ in 0..rdb_read_plain_length(r)? {
                let iid: Arc<[u8]> = Arc::from(rdb_read_string(r)?.as_slice());
                let entry_id = rdb_read_stream_id(r)?;
                state.by_iid.insert(Arc::clone(&iid), entry_id.clone());
                // Redis keeps no time of its own for these: an ID is
                // forgotten by its entry's milliseconds.
                let added_ms = entry_id.ms;
                state.order.push_back(IdmpRecord {
                    iid,
                    entry_id,
                    added_ms,
                });
            }
            if !state.order.is_empty() {
                stream.idmp.producers.insert(producer, state);
            }
        }
        stream.idmp.iids_added = rdb_read_plain_length(r)?;
        stream.idmp.iids_duplicates = rdb_read_plain_length(r)?;
    }
    Ok(KiviDBValue::Stream(Arc::new(parking_lot::RwLock::new(
        stream,
    ))))
}

/// How many of a stream's entries a group whose last-delivered ID is `id`
/// has been delivered, for a stream from before RDB type 19, which did not
/// record it: Redis's `streamEstimateDistanceFromFirstEverEntry`, for a
/// stream that (from such a file) has no deletions on record.
fn estimated_entries_read(stream: &crate::types::StreamInner, id: &crate::types::StreamId) -> u64 {
    use crate::types::ConsumerGroup;
    let key = |id: &crate::types::StreamId| (id.ms, id.seq);
    let added = stream.entries_added;
    let length = stream.entries.len() as u64;
    if added == 0 {
        return 0;
    }
    let last = key(&stream.last_id);
    if key(id) > last {
        return ConsumerGroup::NO_COUNT;
    }
    if length == 0 || key(id) == last {
        return added;
    }
    let first = stream.entries.first_id().as_ref().map(key).unwrap();
    match key(id).cmp(&first) {
        std::cmp::Ordering::Less => added - length,
        std::cmp::Ordering::Equal => added - length + 1,
        std::cmp::Ordering::Greater => ConsumerGroup::NO_COUNT,
    }
}

/// A hash whose fields have their own TTLs (Redis 7.4+). Both forms open with
/// the soonest expiry in the hash, in milliseconds.
///
/// - Type 24, a hash table: the field count, then for each field its TTL,
///   its name and its value. A TTL of 0 is none; any other is the expiry
///   less the soonest one, plus 1.
/// - Type 25, a listpack of field, value, expiry triples, each expiry in
///   Unix milliseconds or 0 for none.
///
/// Fields already past their time are kept with that deadline, for
/// `field_expiry` to remove (and, on a master, to send the `HDEL` of).
fn rdb_read_hash_with_ttls(r: &mut impl Read, type_id: u8) -> io::Result<KiviDBValue> {
    let soonest = rdb_read_millisecond_time(r)?;
    let mut fields: Vec<(Vec<u8>, Vec<u8>, u64)> = Vec::new();
    if type_id == 24 {
        for _ in 0..rdb_read_plain_length(r)? {
            let ttl = rdb_read_plain_length(r)?;
            let field = rdb_read_string(r)?;
            let value = rdb_read_string(r)?;
            let expires_at = if ttl == 0 {
                0
            } else {
                (ttl - 1)
                    .checked_add(
                        u64::try_from(soonest).map_err(|_| rdb_invalid("bad hash expiry"))?,
                    )
                    .ok_or_else(|| rdb_invalid("bad hash expiry"))?
            };
            fields.push((field, value, expires_at));
        }
    } else {
        let elements = lp_elements(&rdb_read_string(r)?)?;
        if elements.len() % 3 != 0 {
            return Err(rdb_invalid(
                "hash listpack is not field, value, TTL triples",
            ));
        }
        let mut lp = LpCursor(elements.iter());
        while !lp.is_empty() {
            let field = lp.bytes()?.to_vec();
            let value = lp.bytes()?.to_vec();
            fields.push((field, value, lp.count()?));
        }
    }

    // A field whose time is up is kept with its deadline, which has passed:
    // this reads `RESTORE`'s Redis payloads too, and what is restored has to
    // be the same on every reader of the stream, whenever each restores it
    // (see the KDB `DUMP` loader). The field goes by `field_expiry`.
    let mut inner =
        crate::types::HashInner::from_fields(crate::types::HashFields::with_capacity(fields.len()));
    for (field, value, expires_at) in fields {
        if expires_at != 0 {
            inner.expiries.insert(&field, expires_at);
        }
        inner.fields.insert_loaded(&field, &value)?;
    }
    Ok(KiviDBValue::HashEx(crate::hash_fields::shared_ex(inner)))
}

/// A set whose members have their own TTLs (Redis 8.12, `SPEXPIRE`). Both
/// forms open with the soonest expiry in the set, in milliseconds (0 when
/// no member has one).
///
/// - Type 34, a listpack of member, expiry pairs, each expiry in Unix
///   milliseconds or 0 for none.
/// - Type 35, a hash table: the member count, then for each member its TTL
///   and its bytes. A TTL of 0 is none; any other is the expiry less the
///   soonest one, plus 1.
///
/// Members already past their time are kept with that deadline, as a hash's
/// fields are (see [`rdb_read_hash_with_ttls`]), for `field_expiry` to
/// remove. A set none of whose members has a TTL any more stays a set with
/// member TTLs, as Redis keeps its encoding.
fn rdb_read_set_with_ttls(r: &mut impl Read, type_id: u8) -> io::Result<Option<KiviDBValue>> {
    let soonest = rdb_read_millisecond_time(r)?;
    let mut members: Vec<(Vec<u8>, u64)> = Vec::new();
    if type_id == 35 {
        for _ in 0..rdb_read_plain_length(r)? {
            let ttl = rdb_read_plain_length(r)?;
            let member = rdb_read_string(r)?;
            let expires_at = if ttl == 0 {
                0
            } else {
                (ttl - 1)
                    .checked_add(
                        u64::try_from(soonest).map_err(|_| rdb_invalid("bad set member expiry"))?,
                    )
                    .ok_or_else(|| rdb_invalid("bad set member expiry"))?
            };
            members.push((member, expires_at));
        }
    } else {
        let elements = lp_elements(&rdb_read_string(r)?)?;
        if elements.len() % 2 != 0 {
            return Err(rdb_invalid("set listpack is not member, TTL pairs"));
        }
        let mut lp = LpCursor(elements.iter());
        while !lp.is_empty() {
            let member = lp.bytes()?.to_vec();
            members.push((member, lp.count()?));
        }
    }
    let mut inner = crate::types::SetInner::from_members(
        crate::member_set::MemberSet::with_capacity(members.len()),
    );
    for (member, expires_at) in members {
        if !inner.members.insert_loaded(&member)? {
            return Err(rdb_invalid("duplicate set members"));
        }
        if expires_at != 0 {
            inner.expiries.insert(&member, expires_at);
        }
    }
    // Nothing there: no key.
    if inner.is_empty() {
        return Ok(None);
    }
    Ok(Some(KiviDBValue::SetEx(crate::member_set::shared_ex(
        inner,
    ))))
}

/// The name a module ID carries: 9 characters of 6 bits each, then 10 bits of
/// encoding version (`moduleTypeEncodeId`).
fn module_type_name(id: u64) -> (String, u64) {
    const CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let name = (0..9)
        .map(|i| CHARS[((id >> (64 - 6 * (i + 1))) & 63) as usize] as char)
        .collect();
    (name, id & 1023)
}

/// The newest RedisJSON encoding version read: the one Redis 8.10 and 8.12
/// write (CBOR documents).
const REJSON_ENCVER_MAX: u64 = 4;

/// A module's value (`RDB_TYPE_MODULE_2`): the module ID, then what the
/// module saved, each piece announced by its kind (`RDB_MODULE_OPCODE_*`),
/// up to an end marker. Only RedisJSON's (`ReJSON-RL`) is read: one string,
/// the document, in CBOR from encoding version 4 (Redis 8) and as JSON text
/// before. Other modules' values (time series, Bloom filters, vector sets)
/// are refused.
fn rdb_read_module_value(r: &mut impl Read) -> io::Result<KiviDBValue> {
    let (name, encoding_version) = module_type_name(rdb_read_plain_length(r)?);
    // The probabilistic types (Bloom filters, ...).
    if let Some(sketch) = crate::sketch::redis_module::read(&name, encoding_version, r)? {
        return Ok(KiviDBValue::Sketch(Arc::new(parking_lot::RwLock::new(
            sketch,
        ))));
    }
    if name != "ReJSON-RL" {
        return Err(rdb_extensions::unrepresentable(format!(
            "values of module type {name} are not supported"
        )));
    }
    if encoding_version > REJSON_ENCVER_MAX {
        return Err(rdb_extensions::unrepresentable(format!(
            "RedisJSON encoding version {encoding_version} is not supported (Redis 8.10 \
             and 8.12 write {REJSON_ENCVER_MAX})"
        )));
    }
    let strings = rdb_read_module_strings(r)?;
    let [document] = strings.as_slice() else {
        return Err(rdb_invalid("a RedisJSON value is not one string"));
    };
    let json: crate::json_tree::Value = if encoding_version >= 4 {
        cbor_to_json(document)?.into()
    } else {
        serde_json::from_slice(document).map_err(|e| rdb_invalid(format!("RedisJSON: {e}")))?
    };
    if crate::commands::json::value_depth(&json) >= crate::commands::json::MAX_DEPTH {
        return Err(rdb_invalid("RedisJSON document nested too deeply"));
    }
    Ok(KiviDBValue::Json(Arc::new(parking_lot::RwLock::new(json))))
}

/// What a module saved, each piece announced by its kind
/// (`RDB_MODULE_OPCODE_*`), up to the end marker. Only the strings are kept.
fn rdb_read_module_strings(r: &mut impl Read) -> io::Result<Vec<Vec<u8>>> {
    let mut strings = Vec::new();
    loop {
        match rdb_read_plain_length(r)? {
            0 => return Ok(strings),
            1 | 2 => {
                rdb_read_plain_length(r)?;
            }
            3 => r.read_exact(&mut [0u8; 4])?,
            4 => r.read_exact(&mut [0u8; 8])?,
            5 => strings.push(rdb_read_string(r)?),
            other => return Err(rdb_invalid(format!("unknown module opcode {other}"))),
        }
    }
}

/// A module's own data (`MODULE_AUX`): the module ID, when it was saved
/// (before or after the keys), then what the module saved.
///
/// The search module's, its index definitions (`ft_index0`) and dictionaries
/// (`scdtype00`), is read past, with a warning the first time it holds any.
/// KiviDB keeps indexes of its own, and `FT.CREATE` indexes the keys already
/// there. Any
/// other module's is refused by its name, as Redis refuses aux data of a
/// module it has not loaded.
fn rdb_skip_module_aux(r: &mut impl Read, warned: &mut bool) -> io::Result<()> {
    let (name, _) = module_type_name(rdb_read_plain_length(r)?);
    // RedisGraph's (`graphdata`), which Redis Stack 6.2 writes into every
    // RDB file, graphs or none, is read past too: a graph itself is a key of
    // module type `graphdata`, and that is refused.
    let graph = name == "graphdata";
    if name != "ft_index0" && name != "scdtype00" && !graph {
        return Err(rdb_extensions::unrepresentable(format!(
            "data of module type {name} (opcode 0xF7) is not supported"
        )));
    }
    // `when_opcode` is always an unsigned integer's, as in Redis.
    if rdb_read_plain_length(r)? != 2 {
        return Err(rdb_invalid("module aux data: bad when_opcode"));
    }
    rdb_read_plain_length(r)?;
    // Redis Stack writes it with nothing in it: a count of 0 and no names.
    let names = rdb_read_module_strings(r)?;
    if !graph && !names.is_empty() && !*warned {
        log_warn!(
            "RDB: the search module's index definitions and dictionaries are not loaded; \
             run FT.CREATE and FT.DICTADD again to make them"
        );
        *warned = true;
    }
    Ok(())
}

/// A CBOR document (RFC 8949) as JSON: what RedisJSON 2.8+ saves. Only what
/// a JSON document can be is read: integers, floats, text, arrays, maps with
/// text keys, true, false and null.
fn cbor_to_json(data: &[u8]) -> io::Result<serde_json::Value> {
    let mut at = 0;
    let value = cbor_value(data, &mut at, 0)?;
    if at != data.len() {
        return Err(rdb_invalid("bytes after the CBOR document"));
    }
    Ok(value)
}

/// The byte string (major type 2, of a definite length) at `at`, if that is
/// what is there.
fn cbor_value_bytes<'a>(data: &'a [u8], at: &mut usize) -> io::Result<Option<&'a [u8]>> {
    let bad = || rdb_invalid("malformed CBOR");
    let head = *data.get(*at).ok_or_else(bad)?;
    if head >> 5 != 2 {
        return Ok(None);
    }
    let info = head & 31;
    let (len, skip) = match info {
        0..=23 => (u64::from(info), 1),
        24 => (u64::from(*data.get(*at + 1).ok_or_else(bad)?), 2),
        25 => (
            u64::from(u16::from_be_bytes(
                data.get(*at + 1..*at + 3)
                    .ok_or_else(bad)?
                    .try_into()
                    .unwrap(),
            )),
            3,
        ),
        26 => (
            u64::from(u32::from_be_bytes(
                data.get(*at + 1..*at + 5)
                    .ok_or_else(bad)?
                    .try_into()
                    .unwrap(),
            )),
            5,
        ),
        27 => (
            u64::from_be_bytes(
                data.get(*at + 1..*at + 9)
                    .ok_or_else(bad)?
                    .try_into()
                    .unwrap(),
            ),
            9,
        ),
        _ => return Ok(None),
    };
    let start = *at + skip;
    let end = start
        .checked_add(usize::try_from(len).map_err(|_| bad())?)
        .ok_or_else(bad)?;
    let bytes = data.get(start..end).ok_or_else(bad)?;
    *at = end;
    Ok(Some(bytes))
}

/// The JSON array an RFC 8746 typed array stands for: tag `64 + 16f + 8s +
/// 4e + ll`, `f` a float, `s` signed, `e` little-endian (for one-byte
/// unsigned, clamped), elements of 2^ll bytes (2^(ll+1) for a float).
/// `None` for one it does not describe, or bytes that do not divide into it.
fn typed_array(tag: u64, bytes: &[u8]) -> Option<serde_json::Value> {
    use serde_json::Value;
    let bits = tag - 64;
    let (float, signed, little, ll) = (bits & 16 != 0, bits & 8 != 0, bits & 4 != 0, bits & 3);
    let size = if float { 2usize << ll } else { 1usize << ll };
    if !bytes.len().is_multiple_of(size) {
        return None;
    }
    let word = |chunk: &[u8]| -> u128 {
        let mut n = 0u128;
        if little && size > 1 {
            for &b in chunk.iter().rev() {
                n = (n << 8) | u128::from(b);
            }
        } else {
            for &b in chunk {
                n = (n << 8) | u128::from(b);
            }
        }
        n
    };
    let mut items = Vec::with_capacity(bytes.len() / size);
    for chunk in bytes.chunks_exact(size) {
        let n = word(chunk);
        let value = match (float, size) {
            (false, _) if signed => {
                let shift = 128 - 8 * size as u32;
                Value::from(((n << shift) as i128 >> shift) as i64)
            }
            (false, _) => Value::from(n as u64),
            (true, 2) => Value::from(f64::from(crate::commands::json_fpha::f16_bits_to_f32(
                n as u16,
            ))),
            (true, 4) => Value::from(f64::from(f32::from_bits(n as u32))),
            (true, 8) => Value::from(f64::from_bits(n as u64)),
            // 128-bit floats: nothing JSON has.
            _ => return None,
        };
        // `Value::from(f64)` is null for a NaN or an infinity, which no
        // JSON document holds.
        if value.is_null() {
            return None;
        }
        items.push(value);
    }
    Some(Value::Array(items))
}

fn cbor_value(data: &[u8], at: &mut usize, depth: usize) -> io::Result<serde_json::Value> {
    use serde_json::Value;
    let bad = || rdb_invalid("malformed CBOR");
    if depth > 1024 {
        return Err(rdb_invalid("CBOR nested too deeply"));
    }
    let take = |at: &mut usize, n: usize| -> io::Result<&[u8]> {
        let bytes = data.get(*at..*at + n).ok_or_else(bad)?;
        *at += n;
        Ok(bytes)
    };
    let head = take(at, 1)?[0];
    let (major, info) = (head >> 5, head & 31);
    // The argument: a number, a length, or (major 7) which simple value.
    let argument = |at: &mut usize| -> io::Result<Option<u64>> {
        Ok(Some(match info {
            0..=23 => u64::from(info),
            24 => u64::from(take(at, 1)?[0]),
            25 => u64::from(u16::from_be_bytes(take(at, 2)?.try_into().unwrap())),
            26 => u64::from(u32::from_be_bytes(take(at, 4)?.try_into().unwrap())),
            27 => u64::from_be_bytes(take(at, 8)?.try_into().unwrap()),
            31 => return Ok(None), // indefinite length
            _ => return Err(bad()),
        }))
    };
    let float = |f: f64| {
        serde_json::Number::from_f64(f)
            .map(Value::Number)
            .ok_or_else(bad)
    };
    match major {
        0 => Ok(Value::from(argument(at)?.ok_or_else(bad)?)),
        1 => {
            let n = argument(at)?.ok_or_else(bad)?;
            let n = i64::try_from(n).map_err(|_| bad())?;
            Ok(Value::from(-1 - n))
        }
        3 => {
            let text = match argument(at)? {
                Some(n) => take(at, usize::try_from(n).map_err(|_| bad())?)?.to_vec(),
                None => {
                    let mut text = Vec::new();
                    while data.get(*at) != Some(&0xFF) {
                        match cbor_value(data, at, depth + 1)? {
                            Value::String(s) => text.extend_from_slice(s.as_bytes()),
                            _ => return Err(bad()),
                        }
                    }
                    *at += 1;
                    text
                }
            };
            String::from_utf8(text)
                .map(Value::String)
                .map_err(|_| bad())
        }
        4 => {
            let mut items = Vec::new();
            match argument(at)? {
                Some(n) => {
                    for _ in 0..n {
                        items.push(cbor_value(data, at, depth + 1)?);
                    }
                }
                None => {
                    while data.get(*at) != Some(&0xFF) {
                        items.push(cbor_value(data, at, depth + 1)?);
                    }
                    *at += 1;
                }
            }
            Ok(Value::Array(items))
        }
        5 => {
            let mut map = serde_json::Map::new();
            let mut entry = |at: &mut usize| -> io::Result<()> {
                let Value::String(key) = cbor_value(data, at, depth + 1)? else {
                    return Err(rdb_invalid("CBOR map key is not text"));
                };
                let value = cbor_value(data, at, depth + 1)?;
                map.insert(key, value);
                Ok(())
            };
            match argument(at)? {
                Some(n) => {
                    for _ in 0..n {
                        entry(at)?;
                    }
                }
                None => {
                    while data.get(*at) != Some(&0xFF) {
                        entry(at)?;
                    }
                    *at += 1;
                }
            }
            Ok(Value::Object(map))
        }
        6 => {
            let tag = argument(at)?.ok_or_else(bad)?;
            // A typed array (RFC 8746): how RedisJSON 8 saves an array of
            // numbers all of one kind, `[1, 2]` as 8-bit integers, `[1.5]`
            // as half floats. It made the whole snapshot unreadable (#157).
            if (64..=87).contains(&tag) {
                let bytes = match cbor_value_bytes(data, at)? {
                    Some(bytes) => bytes,
                    None => return Err(bad()),
                };
                return typed_array(tag, bytes).ok_or_else(bad);
            }
            // Any other tag, such as a date or a big number: the value it tags.
            cbor_value(data, at, depth + 1)
        }
        7 => match info {
            20 => Ok(Value::Bool(false)),
            21 => Ok(Value::Bool(true)),
            22 | 23 => Ok(Value::Null),
            25 => {
                let bits = u16::from_be_bytes(take(at, 2)?.try_into().unwrap());
                float(f64::from(crate::commands::json_fpha::f16_bits_to_f32(bits)))
            }
            26 => float(f64::from(f32::from_be_bytes(
                take(at, 4)?.try_into().unwrap(),
            ))),
            27 => float(f64::from_be_bytes(take(at, 8)?.try_into().unwrap())),
            _ => Err(bad()),
        },
        _ => Err(rdb_invalid("CBOR byte strings have no JSON form")),
    }
}

fn rdb_read_double_v1(r: &mut impl Read) -> io::Result<f64> {
    let mut len_byte = [0u8];
    r.read_exact(&mut len_byte)?;
    match len_byte[0] {
        253 => return Ok(f64::NAN),
        254 => return Ok(f64::INFINITY),
        255 => return Ok(f64::NEG_INFINITY),
        _ => {}
    }
    let mut buf = vec![0u8; len_byte[0] as usize];
    r.read_exact(&mut buf)?;
    std::str::from_utf8(&buf)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad double encoding"))
}

fn rdb_decode_ziplist_into_list(blob: &[u8], deque: &mut VecDeque<Arc<[u8]>>) {
    // Ziplist layout: zlbytes(4) zltail(4) zllen(2) entries... ZLEND(0xFF)
    if blob.len() < 11 {
        return;
    }
    let mut pos = 10usize; // skip header (4+4+2)
    while pos < blob.len() {
        if blob[pos] == 0xFF {
            break;
        } // ZLEND

        // Previous entry length (1 or 5 bytes)
        let prev_len_size = if blob[pos] < 254 { 1 } else { 5 };
        pos += prev_len_size;
        if pos >= blob.len() {
            break;
        }

        // Encoding byte
        let enc = blob[pos];
        pos += 1;

        let entry_bytes: Vec<u8> = match (enc & 0xC0) >> 6 {
            0 => {
                // 6-bit string length
                let slen = (enc & 0x3F) as usize;
                let s = blob.get(pos..pos + slen).unwrap_or(&[]).to_vec();
                pos += slen;
                s
            }
            1 => {
                // 14-bit string length
                if pos >= blob.len() {
                    break;
                }
                let slen = (((enc & 0x3F) as usize) << 8) | blob[pos] as usize;
                pos += 1;
                let s = blob.get(pos..pos + slen).unwrap_or(&[]).to_vec();
                pos += slen;
                s
            }
            2 => {
                // 32-bit string length
                if pos + 4 > blob.len() {
                    break;
                }
                let slen =
                    u32::from_be_bytes([blob[pos], blob[pos + 1], blob[pos + 2], blob[pos + 3]])
                        as usize;
                pos += 4;
                let s = blob.get(pos..pos + slen).unwrap_or(&[]).to_vec();
                pos += slen;
                s
            }
            3 => {
                // Integer encoding
                let val: i64 = match enc {
                    0xC0 => {
                        // INT16
                        if pos + 2 > blob.len() {
                            break;
                        }
                        let v = i16::from_le_bytes([blob[pos], blob[pos + 1]]) as i64;
                        pos += 2;
                        v
                    }
                    0xD0 => {
                        // INT32
                        if pos + 4 > blob.len() {
                            break;
                        }
                        let v = i32::from_le_bytes([
                            blob[pos],
                            blob[pos + 1],
                            blob[pos + 2],
                            blob[pos + 3],
                        ]) as i64;
                        pos += 4;
                        v
                    }
                    0xE0 => {
                        // INT64
                        if pos + 8 > blob.len() {
                            break;
                        }
                        let v = i64::from_le_bytes(blob[pos..pos + 8].try_into().unwrap_or([0; 8]));
                        pos += 8;
                        v
                    }
                    0xF0 => {
                        // INT24
                        if pos + 3 > blob.len() {
                            break;
                        }
                        let v = (blob[pos] as i32)
                            | ((blob[pos + 1] as i32) << 8)
                            | ((blob[pos + 2] as i32) << 16);
                        let v = if v & 0x800000 != 0 { v | !0xFFFFFF } else { v };
                        pos += 3;
                        v as i64
                    }
                    0xFE => {
                        // INT8
                        if pos >= blob.len() {
                            break;
                        }
                        let v = blob[pos] as i8 as i64;
                        pos += 1;
                        v
                    }
                    _ if (enc & 0xF0) == 0xF0 => {
                        // 4-bit immediate int (0-12)
                        ((enc & 0x0F) as i64) - 1
                    }
                    _ => break,
                };
                val.to_string().into_bytes()
            }
            _ => break,
        };
        deque.push_back(Arc::from(entry_bytes.as_slice()));
    }
}

fn malformed_listpack() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "malformed listpack")
}

/// One element of a listpack (Redis's `listpack.c`) at `pos`: its value, an
/// integer as its decimal text, and where the next element begins, past the
/// element's back-length. `Ok(None)` at the end marker.
///
/// The encodings, by the first byte: `0xxxxxxx` a 7-bit unsigned integer;
/// `10xxxxxx` a string of up to 63 bytes; `110xxxxx` and one more byte a
/// 13-bit signed integer; `1110xxxx` and one more byte the length of a
/// string of up to 4095 bytes; `0xF0` and four bytes the length of a longer
/// one; `0xF1` to `0xF4` 16-, 24-, 32- and 64-bit signed integers. The
/// back-length after each element is its length again, 7 bits a byte, so
/// one to five bytes.
///
/// It used to read `10xxxxxx` as a 13-bit integer and every back-length as
/// one byte, so the string "a" came back as 353 (#39).
fn lp_read_element(blob: &[u8], pos: usize) -> io::Result<Option<(Vec<u8>, usize)>> {
    let enc = *blob.get(pos).ok_or_else(malformed_listpack)?;
    if enc == 0xFF {
        return Ok(None);
    }
    let byte = |i: usize| blob.get(pos + i).copied().ok_or_else(malformed_listpack);
    let bytes = |from: usize, n: usize| {
        blob.get(pos + from..pos + from + n)
            .ok_or_else(malformed_listpack)
    };
    let int = |v: i64| v.to_string().into_bytes();
    let (value, len) = if enc & 0x80 == 0 {
        (int(i64::from(enc & 0x7F)), 1)
    } else if enc & 0xC0 == 0x80 {
        let n = usize::from(enc & 0x3F);
        (bytes(1, n)?.to_vec(), 1 + n)
    } else if enc & 0xE0 == 0xC0 {
        let raw = (i64::from(enc & 0x1F) << 8) | i64::from(byte(1)?);
        (int(if raw & 0x1000 != 0 { raw - 0x2000 } else { raw }), 2)
    } else if enc & 0xF0 == 0xE0 {
        let n = (usize::from(enc & 0x0F) << 8) | usize::from(byte(1)?);
        (bytes(2, n)?.to_vec(), 2 + n)
    } else {
        match enc {
            0xF0 => {
                let n = u32::from_le_bytes(bytes(1, 4)?.try_into().unwrap()) as usize;
                (bytes(5, n)?.to_vec(), 5 + n)
            }
            0xF1 => (
                int(i16::from_le_bytes(bytes(1, 2)?.try_into().unwrap()).into()),
                3,
            ),
            // 24 bits, sign-extended by shifting them to the top and back.
            0xF2 => {
                let b = bytes(1, 3)?;
                let v = i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8;
                (int(v.into()), 4)
            }
            0xF3 => (
                int(i32::from_le_bytes(bytes(1, 4)?.try_into().unwrap()).into()),
                5,
            ),
            0xF4 => (int(i64::from_le_bytes(bytes(1, 8)?.try_into().unwrap())), 9),
            _ => return Err(malformed_listpack()),
        }
    };
    let backlen = match len {
        0..=127 => 1,
        128..=16_383 => 2,
        16_384..=2_097_151 => 3,
        2_097_152..=268_435_455 => 4,
        _ => 5,
    };
    let next = pos + len + backlen;
    if next > blob.len() {
        return Err(malformed_listpack());
    }
    Ok(Some((value, next)))
}

/// Every element of a listpack, in order. An error unless the elements run
/// exactly to its end marker, its last byte.
fn lp_elements(blob: &[u8]) -> io::Result<Vec<Vec<u8>>> {
    // The header: total bytes (u32) and element count (u16).
    let mut pos = 6usize;
    if blob.len() < pos + 1 {
        return Err(malformed_listpack());
    }
    let mut out = Vec::new();
    while let Some((value, next)) = lp_read_element(blob, pos)? {
        out.push(value);
        pos = next;
    }
    if pos + 1 != blob.len() {
        return Err(malformed_listpack());
    }
    Ok(out)
}

fn rdb_decode_listpack_into_list(blob: &[u8], deque: &mut VecDeque<Arc<[u8]>>) -> io::Result<()> {
    for value in lp_elements(blob)? {
        deque.push_back(Arc::from(value.as_slice()));
    }
    Ok(())
}

/// field, value, field, value...
fn rdb_decode_listpack_into_hash(blob: &[u8]) -> io::Result<crate::types::HashFields> {
    let elements = lp_elements(blob)?;
    if elements.len() % 2 != 0 {
        return Err(malformed_listpack());
    }
    // Decoded already: the count is what is there.
    let mut hmap = crate::types::HashFields::with_capacity(elements.len() / 2);
    let mut iter = elements.into_iter();
    while let (Some(field), Some(value)) = (iter.next(), iter.next()) {
        hmap.insert_loaded(&field, &value)?;
    }
    Ok(hmap)
}

/// member, score, member, score..., a score as an integer or as text.
fn rdb_decode_listpack_into_zset(blob: &[u8]) -> io::Result<SortedSetInner> {
    let elements = lp_elements(blob)?;
    if elements.len() % 2 != 0 {
        return Err(malformed_listpack());
    }
    let mut ss = SortedSetInner::loader(elements.len() / 2);
    let mut iter = elements.into_iter();
    while let (Some(member), Some(score)) = (iter.next(), iter.next()) {
        let score: f64 = std::str::from_utf8(&score)
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(malformed_listpack)?;
        let score = zset_score_or_error(score)?;
        ss.push_loaded(&member, score)?;
    }
    Ok(ss.finish())
}

/// Load a snapshot and populate the store directly.
/// Handles the platform difference in RwLock::write() internally.
pub fn restore_into_store(dbs: Vec<HashMap<Key, KiviDBValue>>, store: &store::Store) -> usize {
    let mut total = 0usize;
    for (db_idx, map) in dbs.into_iter().enumerate() {
        if db_idx >= store.len() {
            // A snapshot with keys past the store's databases is refused as
            // it is read (see `SNAPSHOT_DATABASES`); this says so if one
            // was not. It used to drop them without a word (#482).
            if !map.is_empty() {
                log_error!(
                    "snapshot: {} keys in database {db_idx} are dropped: the store has {} \
                     databases",
                    map.len(),
                    store.len()
                );
            }
            continue;
        }
        let db = &store[db_idx];
        total += map.len();
        for (key, value) in map {
            let shard = crate::store::get_shard(db, &key);
            let mut shard_map = write_lock!(shard);
            shard_map.insert(Key::from(key), value);
        }
    }
    total
}

/// The KDB image a master sends a replica for a full resync.
///
/// Built directly into a buffer. This used to round-trip through a temp file
/// with one fixed name in the working directory, so two replicas attaching at
/// the same moment wrote, read and deleted the *same* file — each could ship
/// the other's half-written image, or find it already removed.
///
/// It carries key expiries and index definitions as well as values. A replica
/// that received values only came up with every TTL stripped and no search
/// indexes, and stayed that way after being promoted.
// The server itself goes through `freeze_dataset` + `into_payload`, so that
// only the freeze happens with writes held back; this one-call form is for
// the library's users and tests.
#[allow(dead_code)]
pub fn full_sync_payload(
    store: &crate::store::Store,
    index_store: Option<&crate::vector::IndexStore>,
) -> std::io::Result<Vec<u8>> {
    freeze_dataset(store, index_store)?.into_payload()
}

/// A dataset captured at one instant, not yet laid out as a payload.
///
/// Capturing has to happen while writes are held back, so it does as little as
/// it can get away with. A string value is an immutable shared buffer: taking
/// a reference to it *is* a point-in-time copy, and the bytes can be written
/// out later. Every other type is mutable in place behind its own lock, so it
/// has to be serialised there and then. The split keeps the pause proportional
/// to the number of keys plus the size of the non-string values, rather than
/// to the total size of the dataset.
pub struct FrozenDataset {
    dbs: Vec<FrozenDb>,
    index_section: Vec<u8>,
    alias_section: Vec<u8>,
    /// The function libraries at the same instant.
    functions: Option<std::sync::Arc<[u8]>>,
    /// The indexes' languages (see [`write_kdb_language_section`]).
    language_section: Vec<u8>,
    /// The indexes' scores (see [`write_kdb_score_section`]).
    score_section: Vec<u8>,
    /// The indexes made with `NOFREQS` (see [`write_kdb_nofreqs_section`]).
    nofreqs_section: Vec<u8>,
    /// The indexes made with `FILTER` (see [`write_kdb_filter_section`]).
    filter_section: Vec<u8>,
    /// The order of each index's documents, put in order and written after
    /// the capture (see [`write_kdb_order_section`]).
    order_section: OrderCapture,
    /// What all of the above takes, which is no key's and which deleting
    /// keys does not give back: not counted against `maxmemory` while the
    /// capture lives (#284). Counted as it is laid out, not at the end
    /// (#848), and given back as it is freed. Its holds on strings are
    /// counted as the table lets go of them (`store::entry`).
    not_counted: crate::memory_use::NotCounted,
    /// For `dump.kdb`: the spill of each capture thread (#825), read back
    /// as the image is written.
    spills: Vec<SpillStream>,
    /// Time spent on shards and collection ranges per worker slot, summed
    /// across nonempty databases.
    pub(crate) worker_times: Vec<std::time::Duration>,
    /// What the captured time series have of their links.
    series_links: SeriesLinks,
    /// Whether it is still wanted, if that can change while it is written
    /// (see [`FrozenDataset::while_wanted`]).
    wanted: Option<Wanted>,
    /// The storage tier's turn, until it is known where the values on disk are.
    turn: on_disk::Turn,
}

/// After how many times to live an image is asked for again (see
/// [`still_wanted`]).
const ASKED_EVERY_TIMES: usize = 1 << 16;

/// And after how many bytes of strings, each counted as [`ENTRY_COST`] more.
const ASKED_EVERY_BYTES: usize = 16 << 20;
const ENTRY_COST: usize = 64;

/// Says whether an image is still wanted.
type Wanted = Box<dyn Fn() -> bool + Send>;

/// The error of an image that is `wanted` no more.
fn still_wanted(wanted: Option<&Wanted>) -> io::Result<()> {
    match wanted {
        Some(wanted) if !wanted() => Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "the image is not needed any more",
        )),
        _ => Ok(()),
    }
}

/// A buffer the capture lays values out in, which counts what it holds as
/// not to be evicted for as it grows, not when it is done (#848): a list
/// of a gigabyte is a gigabyte in `used_memory` from the first element
/// encoded, and `used_memory - mem_not_counted_for_evict` was read high by
/// that much for as long as the capture took.
#[derive(Default)]
struct CapturedBuf {
    buf: Vec<u8>,
    counted: crate::memory_use::NotCounted,
}

impl CapturedBuf {
    #[inline]
    fn track(&mut self) {
        let capacity = self.buf.capacity();
        if capacity != self.counted.bytes() {
            self.counted.set(capacity);
        }
    }

    /// The bytes, and the count of them: the buffer is theirs now.
    fn finish(self) -> (Vec<u8>, crate::memory_use::NotCounted) {
        (self.buf, self.counted)
    }
}

impl Write for CapturedBuf {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.write_all(data)?;
        Ok(data.len())
    }

    #[inline]
    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.buf.extend_from_slice(data);
        self.track();
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The parts a capture for `dump.kdb` lays the values that are not strings
/// out in (#825). A writer thread writes them in order to a spill file.
/// The snapshot copies them into the dump as it is written.
const SPILL_PART: usize = 1 << 20;

/// How many full parts a capture thread may have waiting for its writer,
/// besides the one it fills and the one being written: 8 MiB a capture
/// thread while the disk keeps up, at most 64 MiB a save.
const SPILL_QUEUE: usize = 6;

/// Start the writer before the initial batch can occupy the entire queue.
/// Ordinary packed lists can then reuse buffers while the scan continues.
const LIST_FIRST_BATCH: usize = 5;

/// Where and in what parts a capture for `dump.kdb` spills.
#[derive(Clone)]
struct Spill {
    /// The dump's directory: the same filesystem and permissions as the
    /// dump's temporary file.
    dir: std::path::PathBuf,
    part: usize,
    queue: usize,
    /// The named file even where `O_TMPFILE` works (tests:
    /// `snapshot-spill-named`).
    named: bool,
    /// A full part waits for room in the queue instead of being held
    /// (tests: `snapshot-spill-waits`, for a bound that does not depend on
    /// how fast the disk is).
    waits: bool,
    /// While set, the writers write nothing, as with a disk that does not
    /// keep up (tests).
    stalled: Option<Arc<std::sync::atomic::AtomicBool>>,
}

impl Spill {
    fn new(dir: std::path::PathBuf) -> Self {
        Self {
            dir,
            part: SPILL_PART,
            queue: SPILL_QUEUE,
            named: crate::aof::injected("snapshot-spill-named"),
            waits: crate::aof::injected("snapshot-spill-waits"),
            stalled: None,
        }
    }
}

/// A spill file: in `dir`, with no name, so that nothing is left in the
/// directory however the save ends. `O_TMPFILE` where the filesystem has it
/// (unless `named`); elsewhere a file named as a dump's temporary file
/// (which a start removes, should the process die between the two steps),
/// removed as soon as it is open.
fn open_spill(dir: &std::path::Path, named: bool) -> io::Result<File> {
    #[cfg(target_os = "linux")]
    if !named {
        use std::os::unix::fs::OpenOptionsExt;
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_TMPFILE)
            .open(dir)
        {
            Ok(file) => return Ok(file),
            // A filesystem without it, or a kernel before 3.11 (which reads
            // the flag as `O_DIRECTORY`).
            Err(e)
                if matches!(
                    e.raw_os_error(),
                    Some(libc::EOPNOTSUPP | libc::EISDIR | libc::EINVAL)
                ) => {}
            Err(e) => return Err(e),
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = named;
    let path = dir.join(crate::aof::temp_dump_name());
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    std::fs::remove_file(&path)?;
    Ok(file)
}

/// A spill file its writer is done with, and the xxh3 of each part it
/// wrote, in the order they were sent: what is read back is checked
/// against it.
struct SpillFile {
    file: File,
    hashes: Vec<u64>,
}

/// A spill writer's thread: it opens the file, writes the parts in the
/// order they are sent, and hands each buffer back for the next part. It,
/// not a capture thread, waits for the disk, and closes the file.
fn write_spill(
    spill: Spill,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    parts: std::sync::mpsc::Receiver<Vec<u8>>,
    back: std::sync::mpsc::Sender<Vec<u8>>,
    yield_after_first: bool,
) -> io::Result<SpillFile> {
    use std::sync::atomic::Ordering;
    if let Some(stalled) = &spill.stalled {
        while stalled.load(Ordering::Acquire) && !cancel.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    if crate::aof::injected_failure("snapshot-spill-open-fails") {
        return Err(io::Error::other(
            "a spill file could not be opened (test failpoint)",
        ));
    }
    let mut file = open_spill(&spill.dir, spill.named)?;
    let mut hashes = Vec::new();
    for mut part in parts {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("the save was given up"));
        }
        // With the file open and a part written.
        if !hashes.is_empty() && crate::aof::injected_failure("snapshot-spill-fails") {
            return Err(io::Error::other("a spill write failed (test failpoint)"));
        }
        hashes.push(xxhash_rust::xxh3::xxh3_64(&part));
        file.write_all(&part)?;
        part.clear();
        // Once the capture is over nobody takes it: it is freed here.
        let _ = back.send(part);
        // A batch of ordinary list buffers can start several writers
        // while the shard workers still need CPU time. Return one buffer
        // for reuse before giving runnable peers a chance to finish.
        if yield_after_first && hashes.len() == 1 {
            std::thread::yield_now();
        }
    }
    Ok(SpillFile { file, hashes })
}

/// A spill writer, as a capture thread sees it.
struct SpillWriter {
    parts: Option<std::sync::mpsc::SyncSender<Vec<u8>>>,
    back: std::sync::mpsc::Receiver<Vec<u8>>,
    thread: Option<std::thread::JoinHandle<io::Result<SpillFile>>>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

impl SpillWriter {
    fn start(spill: &Spill, index: usize, yield_after_first: bool) -> io::Result<Self> {
        use crate::cpus::BuilderExt as _;
        let (parts, received) = std::sync::mpsc::sync_channel(spill.queue);
        let (back, returned) = std::sync::mpsc::channel();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (theirs, stop) = (spill.clone(), cancel.clone());
        let thread = std::thread::Builder::new()
            .name(format!("kividb-spill-{index}"))
            .spawn_released(move || write_spill(theirs, stop, received, back, yield_after_first))?;
        Ok(Self {
            parts: Some(parts),
            back: returned,
            thread: Some(thread),
            cancel,
        })
    }
}

impl Drop for SpillWriter {
    /// A save given up before its writer was waited for: the writer stops
    /// at its next part and closes the file itself. Closing a large file
    /// with no name frees its blocks there and then (on ext4, before
    /// `close` returns): that is not done here, where writes may be held.
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.parts = None;
    }
}

/// What a capture thread spills: its writer, and the buffers it lays values
/// out in. The capture threads of the same index in each database use it in
/// turn, so that a save has at most one spill file a capture thread (8).
#[derive(Default)]
struct SpillStream {
    /// Started when the first part is sent.
    writer: Option<SpillWriter>,
    /// An empty buffer, for the next capture thread.
    spare: Option<Vec<u8>>,
    /// Where the next part sent goes in the file, and its number.
    offset: u64,
    sent: usize,
    /// The buffers made and not freed, but for those parts hold: what they
    /// take is counted here (#848).
    buffers: usize,
    counted: crate::memory_use::NotCounted,
    /// Once the writer is done: the file, or why there is none.
    written: Option<io::Result<SpillFile>>,
}

impl SpillStream {
    /// A buffer for a part: the spare, one the writer is done with, or a
    /// new one.
    fn buffer(&mut self, spill: &Spill) -> Vec<u8> {
        if let Some(buffer) = self.spare.take() {
            return buffer;
        }
        if let Some(writer) = &self.writer
            && let Ok(buffer) = writer.back.try_recv()
        {
            // Parts held while the writer was behind come back too, once
            // they are sent: past what the queue needs, they are freed.
            while self.buffers > spill.queue + 2 {
                let Ok(extra) = writer.back.try_recv() else {
                    break;
                };
                drop(extra);
                self.buffers -= 1;
                self.counted.release(spill.part);
            }
            return buffer;
        }
        self.buffers += 1;
        self.counted.add(spill.part);
        Vec::with_capacity(spill.part)
    }

    /// Send `part` to the writer, started on the first: the piece of the
    /// file it is to be, or `part` back when the queue is full.
    fn send(
        &mut self,
        spill: &Spill,
        index: usize,
        part: Vec<u8>,
        yield_after_first: bool,
    ) -> io::Result<Result<Piece, Vec<u8>>> {
        use std::sync::mpsc::TrySendError;
        if self.writer.is_none() {
            self.writer = Some(SpillWriter::start(spill, index, yield_after_first)?);
        }
        let len = part.len();
        let to = self
            .writer
            .as_ref()
            .and_then(|writer| writer.parts.as_ref())
            .ok_or_else(|| io::Error::other("the spill writer is closed"))?;
        let sent = if spill.waits {
            to.send(part)
                .map_err(|refused| TrySendError::Disconnected(refused.0))
        } else {
            to.try_send(part)
        };
        match sent {
            Ok(()) => {
                let piece = Piece::Spilled {
                    stream: index,
                    seq: self.sent,
                    offset: self.offset,
                    len,
                };
                self.sent += 1;
                self.offset += len as u64;
                Ok(Ok(piece))
            }
            Err(TrySendError::Full(part)) => Ok(Err(part)),
            // The writer stopped: it failed, and says why.
            Err(TrySendError::Disconnected(_)) => Err(match self.file() {
                Err(e) => e,
                Ok(_) => io::Error::other("the spill writer stopped"),
            }),
        }
    }

    /// The capture is over: the spare is freed, and the writer told that
    /// nothing more comes.
    fn captured(&mut self, spill: &Spill) {
        if self.spare.take().is_some() {
            self.buffers -= 1;
            self.counted.release(spill.part);
        }
        if let Some(writer) = &mut self.writer {
            writer.parts = None;
        }
    }

    /// The spill file once its writer has written everything sent to it (it
    /// is waited for here, after the capture), and the buffers it handed
    /// back freed.
    fn file(&mut self) -> io::Result<&SpillFile> {
        if self.written.is_none() {
            let thread = self.writer.as_mut().and_then(|writer| {
                writer.parts = None;
                writer.thread.take()
            });
            let written = match thread {
                Some(thread) => thread
                    .join()
                    .unwrap_or_else(|_| Err(io::Error::other("a spill writer panicked"))),
                None => Err(io::Error::other("nothing was spilled here")),
            };
            self.writer = None;
            self.spare = None;
            self.buffers = 0;
            self.counted.set(0);
            self.written = Some(written);
        }
        match self.written.as_ref() {
            Some(Ok(file)) => Ok(file),
            Some(Err(e)) => Err(io::Error::new(e.kind(), e.to_string())),
            None => unreachable!("set above"),
        }
    }
}

/// A piece of what a capture thread laid out: in memory, or written to its
/// spill file at `offset`, the `seq`th part sent there.
enum Piece {
    Held(Vec<u8>),
    Spilled {
        stream: usize,
        seq: usize,
        offset: u64,
        len: usize,
    },
}

/// What a capture thread laid out of the values that are not strings, in
/// order: together the pieces are the bytes a [`CapturedBuf`] would have
/// held, so the image does not change.
#[derive(Default)]
struct EncodedPart {
    pieces: Vec<Piece>,
}

impl EncodedPart {
    fn len(&self) -> usize {
        self.pieces
            .iter()
            .map(|piece| match piece {
                Piece::Held(bytes) => bytes.len(),
                Piece::Spilled { len, .. } => *len,
            })
            .sum()
    }

    /// Read what [`write_to`](Self::write_to) would write.
    fn read_back<'a>(
        self,
        spills: &'a mut [SpillStream],
        not_counted: &'a mut crate::memory_use::NotCounted,
    ) -> ReadBack<'a> {
        ReadBack {
            pieces: self.pieces.into_iter(),
            spills,
            not_counted,
            piece: Vec::new(),
            len: 0,
            at: 0,
            counted: 0,
        }
    }

    /// Write the part out, piece by piece: a spilled one is read back from
    /// its file (into `read`), checked against the xxh3 its writer took of
    /// it, and its blocks given back once copied. A piece read back
    /// otherwise than it was written fails the save.
    fn write_to(
        self,
        out: &mut impl Write,
        spills: &mut [SpillStream],
        not_counted: &mut crate::memory_use::NotCounted,
        read: &mut Vec<u8>,
    ) -> io::Result<()> {
        for piece in self.pieces {
            match piece {
                Piece::Held(bytes) => {
                    out.write_all(&bytes)?;
                    // Freed first, and counted again after: a piece can be
                    // a large collection laid out whole, hundreds of
                    // megabytes that the allocator takes tens of
                    // milliseconds to give back, and its bytes stay out of
                    // what `maxmemory` is measured against until it has.
                    let capacity = bytes.capacity();
                    if capacity >= 1 << 20 && crate::aof::injected("snapshot-frees-slowly") {
                        // A large piece, slow to give back: a test's other
                        // clients write meanwhile.
                        std::thread::sleep(std::time::Duration::from_millis(500));
                    }
                    drop(bytes);
                    not_counted.release(capacity);
                }
                Piece::Spilled {
                    stream,
                    seq,
                    offset,
                    len,
                } => {
                    let bytes = read_piece(spills, (stream, seq), (offset, len), read)?;
                    out.write_all(bytes)?;
                    give_back(&spills[stream].file()?.file, offset, len);
                }
            }
        }
        Ok(())
    }
}

/// A spilled piece, the `seq`th sent to the spill file of `stream`, read back into
/// `read` and checked against the xxh3 its writer took of it.
fn read_piece<'a>(
    spills: &mut [SpillStream],
    (stream, seq): (usize, usize),
    (offset, len): (u64, usize),
    read: &'a mut Vec<u8>,
) -> io::Result<&'a [u8]> {
    let spilled = spills
        .get_mut(stream)
        .ok_or_else(|| io::Error::other("a spill file that is not there"))?
        .file()?;
    if read.len() < len {
        read.resize(len, 0);
    }
    let bytes = &mut read[..len];
    read_spilled(&spilled.file, bytes, offset)?;
    if crate::aof::injected_failure("snapshot-spill-read-fails") {
        return Err(io::Error::other(
            "a spill file could not be read (test failpoint)",
        ));
    }
    if crate::aof::injected("snapshot-spill-reads-wrong") {
        bytes[len / 2] ^= 1;
    }
    if spilled.hashes.get(seq) != Some(&xxhash_rust::xxh3::xxh3_64(bytes)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "the spill file reads back otherwise than it was written \
                 ({len} bytes at {offset})"
            ),
        ));
    }
    Ok(bytes)
}

/// An [`EncodedPart`] being read ([`EncodedPart::read_back`]).
struct ReadBack<'a> {
    pieces: std::vec::IntoIter<Piece>,
    spills: &'a mut [SpillStream],
    not_counted: &'a mut crate::memory_use::NotCounted,
    /// The piece being read: its length, how far it was read, and what its buffer
    /// is counted as.
    piece: Vec<u8>,
    len: usize,
    at: usize,
    counted: usize,
}

impl ReadBack<'_> {
    /// Go on to the next piece: whether there is one.
    fn next_piece(&mut self) -> io::Result<bool> {
        let Some(piece) = self.pieces.next() else {
            return Ok(false);
        };
        self.at = 0;
        match piece {
            // Counted already, since it was laid out.
            Piece::Held(bytes) => {
                self.len = bytes.len();
                self.piece = bytes;
                self.not_counted.release(self.counted);
                self.counted = self.piece.capacity();
            }
            Piece::Spilled {
                stream,
                seq,
                offset,
                len,
            } => {
                self.len = 0;
                read_piece(self.spills, (stream, seq), (offset, len), &mut self.piece)?;
                give_back(&self.spills[stream].file()?.file, offset, len);
                self.len = len;
                let now = self.piece.capacity();
                self.not_counted.add(now - self.counted);
                self.counted = now;
            }
        }
        Ok(true)
    }
}

impl Drop for ReadBack<'_> {
    fn drop(&mut self) {
        // Freed first, and counted again after.
        self.piece = Vec::new();
        self.not_counted.release(self.counted);
    }
}

impl Read for ReadBack<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        while self.at == self.len {
            if !self.next_piece()? {
                return Ok(0);
            }
        }
        let n = into.len().min(self.len - self.at);
        into[..n].copy_from_slice(&self.piece[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// `len` bytes of a spill file at `offset`.
fn read_spilled(file: &File, bytes: &mut [u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.read_exact_at(bytes, offset)
    }
    #[cfg(not(unix))]
    {
        use std::io::{Seek, SeekFrom};
        let mut file = file;
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(bytes)
    }
}

/// The blocks of a piece of a spill file copied into the dump, given back
/// (Linux, `FALLOC_FL_PUNCH_HOLE`): the spill files then take what is still
/// to be copied, not the collections' part of the dump whole. Best effort:
/// on a filesystem without it the blocks go when the file is closed.
fn give_back(file: &File, offset: u64, len: usize) {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        let (Ok(offset), Ok(len)) = (libc::off_t::try_from(offset), libc::off_t::try_from(len))
        else {
            return;
        };
        // SAFETY: `fallocate` on an open descriptor this `File` owns, with
        // no pointers; whatever it returns is ignored.
        unsafe {
            libc::fallocate(
                file.as_raw_fd(),
                libc::FALLOC_FL_PUNCH_HOLE | libc::FALLOC_FL_KEEP_SIZE,
                offset,
                len,
            );
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (file, offset, len);
}

/// What a capture thread lays the values that are not strings out in.
/// Without a [`Spill`] (a full sync's or a backup's image, made in memory
/// anyway), one buffer that grows as a `Vec` does, counted as it grows, as
/// a [`CapturedBuf`] is. With one, send parts of [`Spill::part`] in order.
/// Parts can wait in memory before the first send for packed lists or
/// while the writer is behind. The capture need not wait for the disk.
struct SpillingBuf<'a> {
    spill: Option<(&'a Spill, usize, &'a mut SpillStream)>,
    /// The part being filled: no buffer until the first byte. What a write
    /// that fits in it costs is a copy and a comparison, as a `Vec`'s.
    current: Vec<u8>,
    pieces: Vec<Piece>,
    /// Held pieces awaiting the first send or room in the queue, oldest first.
    waiting: VecDeque<usize>,
    /// Batch the first ordinary list parts while the shard workers are busy.
    batch_list: bool,
    /// Bytes held in `waiting` (#848), or in `current` without a spill.
    counted: crate::memory_use::NotCounted,
}

impl<'a> SpillingBuf<'a> {
    fn new(spill: Option<(&'a Spill, usize, &'a mut SpillStream)>) -> Self {
        Self {
            spill,
            current: Vec::new(),
            pieces: Vec::new(),
            waiting: VecDeque::new(),
            batch_list: false,
            counted: crate::memory_use::NotCounted::default(),
        }
    }

    /// Send the oldest held part first. Keep the current part if gathering
    /// the initial batch or if the queue is full.
    fn ship(&mut self, batch_list: bool) -> io::Result<()> {
        let Some((spill, index, stream)) = &mut self.spill else {
            return Ok(());
        };
        let (spill, index) = (*spill, *index);
        let full = std::mem::take(&mut self.current);
        // Delay only the first send. Leave a slot for the current part.
        // The normal held-piece accounting covers the buffered prefix.
        let gather = batch_list
            && stream.writer.is_none()
            && self.waiting.len() + 1 < spill.queue.min(LIST_FIRST_BATCH);
        while !gather && let Some(&at) = self.waiting.front() {
            let Piece::Held(bytes) =
                std::mem::replace(&mut self.pieces[at], Piece::Held(Vec::new()))
            else {
                unreachable!("only held pieces wait");
            };
            match stream.send(spill, index, bytes, batch_list)? {
                Ok(piece) => {
                    self.pieces[at] = piece;
                    self.waiting.pop_front();
                    // Its buffer comes back to the stream.
                    self.counted.release(spill.part);
                    stream.buffers += 1;
                    stream.counted.add(spill.part);
                }
                Err(bytes) => {
                    self.pieces[at] = Piece::Held(bytes);
                    break;
                }
            }
        }
        let sent = if !gather && self.waiting.is_empty() {
            stream.send(spill, index, full, false)?
        } else {
            Err(full)
        };
        match sent {
            Ok(piece) => self.pieces.push(piece),
            Err(full) => {
                self.waiting.push_back(self.pieces.len());
                self.pieces.push(Piece::Held(full));
                stream.buffers -= 1;
                stream.counted.release(spill.part);
                self.counted.add(spill.part);
            }
        }
        Ok(())
    }

    /// End an encoded run at a deferred entry or at the end of a shard.
    /// A short part alone need not start a spill writer.
    fn end_piece(&mut self) -> io::Result<()> {
        let Some((spill, _, stream)) = &mut self.spill else {
            unreachable!("only disk captures have piece boundaries");
        };
        let spilling = stream.writer.is_some();
        if self.current.is_empty() {
            if self.current.capacity() > 0 {
                stream.spare = Some(std::mem::take(&mut self.current));
            }
        } else if spilling || !self.waiting.is_empty() {
            // A list may have filled several parts without starting a writer.
            self.ship(false)?;
        } else {
            // Less than a part, and nothing spilled yet: kept in memory, as
            // without a spill, rather than a writer started for it.
            let mut rest = std::mem::take(&mut self.current);
            rest.shrink_to_fit();
            stream.buffers -= 1;
            stream.counted.release(spill.part);
            self.counted.add(rest.capacity());
            self.pieces.push(Piece::Held(rest));
        }
        Ok(())
    }

    /// The part, and the count of what it holds in memory.
    fn finish(mut self) -> io::Result<(EncodedPart, crate::memory_use::NotCounted)> {
        if self.spill.is_none() {
            let pieces = vec![Piece::Held(self.current)];
            return Ok((EncodedPart { pieces }, self.counted));
        }
        self.end_piece()?;
        Ok((
            EncodedPart {
                pieces: self.pieces,
            },
            self.counted,
        ))
    }
}

impl SpillingBuf<'_> {
    /// What does not fit in `current`: it grows (no spill), or it is sent
    /// and the rest goes into the next part.
    #[inline(never)]
    fn write_on(&mut self, mut data: &[u8]) -> io::Result<()> {
        let Some((spill, _, stream)) = &mut self.spill else {
            self.current.extend_from_slice(data);
            let capacity = self.current.capacity();
            if capacity != self.counted.bytes() {
                self.counted.set(capacity);
            }
            return Ok(());
        };
        let part = spill.part;
        if self.current.capacity() == 0 {
            self.current = stream.buffer(spill);
        }
        loop {
            let room = part.saturating_sub(self.current.len());
            if data.len() <= room {
                self.current.extend_from_slice(data);
                return Ok(());
            }
            let (now, rest) = data.split_at(room);
            self.current.extend_from_slice(now);
            data = rest;
            self.ship(self.batch_list)?;
            if let Some((spill, _, stream)) = &mut self.spill {
                self.current = stream.buffer(spill);
            }
        }
    }
}

impl Write for SpillingBuf<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.write_all(data)?;
        Ok(data.len())
    }

    #[inline(always)]
    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        if data.len() <= self.current.capacity() - self.current.len() {
            self.current.extend_from_slice(data);
            return Ok(());
        }
        self.write_on(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A writer that counts what goes through it: the size of a plain image
/// as it is written (`INFO persistence`).
struct CountingWriter<W: Write> {
    out: W,
    bytes: u64,
}

impl<W: Write> Write for CountingWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = self.out.write(data)?;
        self.bytes += n as u64;
        Ok(n)
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.out.write_all(data)?;
        self.bytes += data.len() as u64;
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// One shard worker's part of the capture. It holds string entries and
/// collections awaiting range encoding, copies the probabilistic values
/// (see [`FrozenDb::sketches`]) and encodes the remaining values. It also
/// records non-string expiries and tracks memory excluded from eviction.
struct FrozenPart {
    deferred: Vec<large_collection::Pending>,
    strings: Vec<store::EntryRef>,
    encoded: EncodedPart,
    sketches: Vec<(Key, crate::sketch::Sketch)>,
    timed: Vec<(Key, u64)>,
    on_disk: on_disk::Kept,
    counted: crate::memory_use::NotCounted,
    series_links: SeriesLinks,
}

/// What the held entries, copies and times to live of a part take, as the
/// vectors that hold them.
fn part_bytes(
    strings: &Vec<store::EntryRef>,
    sketches: &Vec<(Key, crate::sketch::Sketch)>,
    timed: &Vec<(Key, u64)>,
    on_disk: &on_disk::Kept,
) -> usize {
    strings.capacity() * std::mem::size_of::<store::EntryRef>()
        + sketches.capacity() * std::mem::size_of::<(Key, crate::sketch::Sketch)>()
        + timed.capacity() * std::mem::size_of::<(Key, u64)>()
        + on_disk.bytes()
}

#[derive(Default)]
struct FrozenDb {
    /// One part per thread of the capture (see [`freeze`]).
    strings: Vec<Vec<store::EntryRef>>,
    /// Complete KDB entries for every non-string key, likewise: for
    /// `dump.kdb`, mostly in the capture threads' spill files (#825).
    encoded: Vec<EncodedPart>,
    /// The probabilistic values, as copies that share their bytes with the
    /// store's (`sketch::bloom::LayerBytes`): taken in no time while writes
    /// are held, and laid out once they go on again. A write meanwhile
    /// copies the layer it writes to, not the capture.
    sketches: Vec<Vec<(Key, crate::sketch::Sketch)>>,
    /// The non-string keys with a time to live, and when it ends (Unix
    /// milliseconds), likewise.
    timed: Vec<Vec<(Key, u64)>>,
    /// The keys whose values are on disk, whatever their types, likewise: read
    /// and written once writes go on again.
    on_disk: on_disk::OfDb,
}

/// Capture the dataset. The caller is expected to hold the write gate
/// (`write_gate::cut`) so that nothing changes underneath.
pub fn freeze_dataset(
    store: &crate::store::Store,
    index_store: Option<&crate::vector::IndexStore>,
) -> std::io::Result<FrozenDataset> {
    let mut turn = on_disk::Turn::take(crate::tier::capture::CaptureKind::FullSync)?;
    freeze_dataset_at(&mut turn, store, index_store)
}

/// [`freeze_dataset`], with the turn its capture took before writes were held. It is
/// the caller's still if this fails: to be dropped once writes go on again.
pub fn freeze_dataset_at(
    turn: &mut on_disk::Turn,
    store: &crate::store::Store,
    index_store: Option<&crate::vector::IndexStore>,
) -> std::io::Result<FrozenDataset> {
    freeze(turn, store, index_store, false, None, false)
}

/// [`freeze_dataset`] for `dump.kdb`: with the vector indexes' graphs, which
/// a replica rebuilds but a restart should not have to.
///
/// What a capture thread lays out goes, [`SPILL_PART`] at a time, to a
/// spill file in the working directory, the dump's (#825); in a unit test,
/// the system's temporary directory.
#[cfg(test)]
fn freeze_dataset_for_disk(
    store: &crate::store::Store,
    index_store: Option<&crate::vector::IndexStore>,
) -> std::io::Result<FrozenDataset> {
    let turn = &mut on_disk::Turn::default();
    freeze(turn, store, index_store, true, Some(&disk_spill()), false)
}

fn disk_spill() -> Spill {
    Spill::new(if cfg!(test) {
        std::env::temp_dir()
    } else {
        std::path::PathBuf::from(".")
    })
}

/// Only a caller holding the write gate can move work past the shard lock.
/// Borrow the actual cut so that it outlives the entire capture.
/// `turn` was taken before the cut, as for [`freeze_dataset_at`].
pub(crate) fn freeze_disk_at_cut(
    turn: &mut on_disk::Turn,
    store: &crate::store::Store,
    index_store: Option<&crate::vector::IndexStore>,
    cut: Option<&crate::write_gate::CutGuard>,
) -> std::io::Result<FrozenDataset> {
    let spill = disk_spill();
    freeze(turn, store, index_store, true, Some(&spill), cut.is_some())
}

fn freeze(
    turn: &mut on_disk::Turn,
    store: &crate::store::Store,
    index_store: Option<&crate::vector::IndexStore>,
    with_graphs: bool,
    spill: Option<&Spill>,
    exclusive: bool,
) -> std::io::Result<FrozenDataset> {
    // Writes are held for all of this, and it is a pass over every key: it
    // is spread over several threads, a run of shards each, and a key is
    // copied as the store keeps it (inline up to 24 bytes) rather than into
    // an allocation of its own. With ten million keys on a node it took
    // seconds on one thread, and grew with the keys.
    let threads = crate::cpus::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 8);
    let how = (exclusive, turn.is_taken());
    let mut frozen = freeze_with_threads(store, index_store, with_graphs, spill, threads, how)?;
    frozen.turn = std::mem::take(turn);
    Ok(frozen)
}

/// Smaller databases give all their shards to one capture worker.
const PARALLEL_CAPTURE_MIN_KEYS: usize = 100_000;

/// Join every worker, even on error. A peer can report cancellation
/// before we join the worker whose I/O error caused it.
fn join_capture_workers<T>(
    handles: Vec<std::thread::ScopedJoinHandle<'_, io::Result<T>>>,
    failed: &std::sync::atomic::AtomicBool,
) -> io::Result<Vec<T>> {
    let mut values = Vec::with_capacity(handles.len());
    let mut error: Option<io::Error> = None;
    for worker in handles {
        match worker
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("capture worker panicked")))
        {
            Ok(value) => values.push(value),
            Err(e) => {
                failed.store(true, std::sync::atomic::Ordering::Relaxed);
                if error
                    .as_ref()
                    .is_none_or(|first| first.kind() == io::ErrorKind::Interrupted)
                {
                    error = Some(e);
                }
            }
        }
    }
    match error {
        Some(error) => Err(error),
        None => Ok(values),
    }
}

/// `exclusive`: under the cut. `turn`: its capture has one (`on_disk`).
fn freeze_with_threads(
    store: &crate::store::Store,
    index_store: Option<&crate::vector::IndexStore>,
    with_graphs: bool,
    spill: Option<&Spill>,
    threads: usize,
    (exclusive, turn): (bool, bool),
) -> io::Result<FrozenDataset> {
    let split = exclusive && threads > 1 && spill.is_some();
    let mut worker_times = Vec::with_capacity(threads);
    let mut dbs = Vec::with_capacity(store.len());
    // What the capture lays out, counted as each thread makes it (#848).
    let mut not_counted = crate::memory_use::NotCounted::default();
    // One spill a capture thread, used by that thread of each database.
    let mut spills: Vec<SpillStream> = match spill {
        Some(_) => (0..threads).map(|_| SpillStream::default()).collect(),
        None => Vec::new(),
    };
    // Set by a capture thread that fails: the others stop at their next
    // shard, and writes are held only as long as it takes to find out.
    let failed = std::sync::atomic::AtomicBool::new(false);
    // Read with writes held, before any series is captured.
    let mut series_links = SeriesLinks::for_image();
    for (at, db) in store.iter().enumerate() {
        let shards: Vec<_> = db.iter().collect();
        let keys: usize = shards.iter().map(|shard| read_lock!(shard).len()).sum();
        // Only a cut makes this count stable. Keep the database (and its
        // end marker) without starting a thread to scan empty shards.
        if exclusive && keys == 0 {
            dbs.push(FrozenDb {
                on_disk: on_disk::OfDb::of(at),
                ..FrozenDb::default()
            });
            continue;
        }
        let per = if keys < PARALLEL_CAPTURE_MIN_KEYS {
            shards.len().max(1)
        } else {
            shards.len().div_ceil(threads).max(1)
        };
        let failed = &failed;
        let scanning = std::sync::atomic::AtomicUsize::new(shards.len().div_ceil(per));
        let scanning = &scanning;
        // Only two active shard workers can exchange a suffix. Larger
        // teams and small databases retain the fixed shard runs.
        let share = (split && threads == 2 && shards.len() > per)
            .then(|| ShardShare::new(per, shards.len()));
        let share = share.as_ref();
        let mut streams = spills.iter_mut().enumerate();
        let parts = std::thread::scope(|scope| {
            let handles = shards
                .chunks(per)
                .map(|run| {
                    let out = spill
                        .zip(streams.next())
                        .map(|(spill, (slot, stream))| (spill, slot, stream));
                    let share = share.map(|share| (share, shards.as_slice()));
                    scope.spawn_released(move || {
                        let started = std::time::Instant::now();
                        let captured = capture_slot(
                            turn,
                            run,
                            out,
                            failed,
                            split.then_some((scanning, threads)),
                            share,
                        );
                        if captured.is_err() {
                            failed.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        captured.map(|part| (part, started.elapsed()))
                    })
                })
                .collect();
            join_capture_workers(handles, failed)
        })?;
        let mut frozen = FrozenDb {
            on_disk: on_disk::OfDb::of(at),
            ..FrozenDb::default()
        };
        // Charge each worker for its own run and any suffix it took.
        if keys != 0 && parts.len() > worker_times.len() {
            worker_times.resize(parts.len(), std::time::Duration::ZERO);
        }
        let mut runs = Vec::with_capacity(parts.len() + usize::from(share.is_some()));
        let mut tail = None;
        for (slot, ((part, stolen), elapsed)) in parts.into_iter().enumerate() {
            if keys != 0 {
                worker_times[slot] += elapsed;
            }
            runs.push(part);
            if let Some(suffix) = stolen {
                debug_assert!(tail.is_none());
                tail = Some((1 - slot, suffix));
            }
        }
        // The spill stream follows the worker. The bytes, strings, TTLs
        // and deferred entries must instead follow the original shard order.
        if let Some((owner, suffix)) = tail {
            runs.insert(owner + 1, suffix);
        }
        let mut pending = Vec::new();
        for (index, part) in runs.into_iter().enumerate() {
            not_counted.absorb(part.counted);
            series_links.join(part.series_links);
            frozen.strings.push(part.strings);
            if !part.deferred.is_empty() {
                pending.push((index, part.deferred));
            }
            frozen.encoded.push(part.encoded);
            frozen.sketches.push(part.sketches);
            frozen.timed.push(part.timed);
            frozen.on_disk.push(part.on_disk);
        }
        if let Some(spill) = spill
            && !pending.is_empty()
        {
            large_collection::finish(
                pending,
                &mut frozen.encoded,
                spill,
                &mut spills,
                &mut worker_times,
                &mut not_counted,
                failed,
            )?;
        }
        dbs.push(frozen);
    }
    for stream in &mut spills {
        if let Some(spill) = spill {
            stream.captured(spill);
        }
    }

    // For a replica, schemas only: HNSW graphs are large and a replica
    // rebuilds them from the values it has just been sent.
    let mut index_section = CapturedBuf::default();
    if with_graphs {
        write_kdb_index_sections(&mut index_section, index_store)?;
    } else {
        write_kdb_index_schemas_only(&mut index_section, index_store)?;
    }
    let mut alias_section = CapturedBuf::default();
    write_kdb_alias_section(&mut alias_section, index_store)?;
    let mut language_section = CapturedBuf::default();
    write_kdb_language_section(&mut language_section, index_store)?;
    let functions = function_libraries();
    let mut score_section = CapturedBuf::default();
    let mut nofreqs_section = CapturedBuf::default();
    let mut filter_section = CapturedBuf::default();
    write_kdb_score_section(&mut score_section, index_store)?;
    write_kdb_nofreqs_section(&mut nofreqs_section, index_store)?;
    write_kdb_filter_section(&mut filter_section, index_store)?;
    // A copy of the numbers and of the pointers to the keys: the sorting
    // and the writing come after writes go on.
    let order_section = OrderCapture::take(index_store);
    not_counted.add(order_section.bytes());
    not_counted.add(functions.as_ref().map_or(0, |f| f.len()));
    let mut settle = |section: CapturedBuf| {
        let (bytes, counted) = section.finish();
        not_counted.absorb(counted);
        bytes
    };
    let index_section = settle(index_section);
    let alias_section = settle(alias_section);
    let language_section = settle(language_section);
    let score_section = settle(score_section);
    let nofreqs_section = settle(nofreqs_section);
    let filter_section = settle(filter_section);
    // Everything is laid out, and counted: a test reads memory here.
    crate::aof::failpoint("snapshot-captured");

    Ok(FrozenDataset {
        wanted: None,
        turn: on_disk::Turn::default(),
        dbs,
        index_section,
        alias_section,
        functions,
        language_section,
        score_section,
        nofreqs_section,
        filter_section,
        order_section,
        not_counted,
        spills,
        worker_times,
        series_links,
    })
}

/// Two fixed runs, with at most one hand-off. A worker claims its next
/// shard before locking it. An idle peer can take the last half of the
/// unclaimed shards in one operation, never a shard already in progress.
/// The range lock is never held across shard locks, encoding or I/O.
struct ShardShare([parking_lot::Mutex<std::ops::Range<usize>>; 2]);

impl ShardShare {
    fn new(mid: usize, len: usize) -> Self {
        Self([
            parking_lot::Mutex::new(0..mid),
            parking_lot::Mutex::new(mid..len),
        ])
    }

    fn take_suffix(&self, slot: usize) -> std::ops::Range<usize> {
        let mut range = self.0[1 - slot].lock();
        let end = range.end;
        range.end -= range.len().div_ceil(2);
        range.end..end
    }
}

/// A slot leaves the scan just once, even when it takes a second run.
/// The two runs reuse one spill stream but keep separate output positions.
fn capture_slot(
    turn: bool,
    run: &[&store::Shard],
    out: Option<(&Spill, usize, &mut SpillStream)>,
    failed: &std::sync::atomic::AtomicBool,
    team: Option<(&std::sync::atomic::AtomicUsize, usize)>,
    share: Option<(&ShardShare, &[&store::Shard])>,
) -> io::Result<(FrozenPart, Option<FrozenPart>)> {
    let ((scanning, _), (spill, slot, stream)) = match (team, out) {
        (Some(team), Some(out)) => (team, out),
        (_, out) => {
            return capture_run(turn, run, out, failed, None, None).map(|part| (part, None));
        }
    };
    let mut part = capture_run(
        turn,
        run,
        Some((spill, slot, stream)),
        failed,
        team,
        share.map(|(ranges, _)| &ranges.0[slot]),
    )?;
    scanning.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    if part.deferred.len() > 1 {
        large_collection::start_ready(
            &mut part.deferred,
            (spill, slot, stream),
            scanning,
            failed,
            &mut part.counted,
        )?;
    }
    if let Some((ranges, shards)) = share {
        let tail = ranges.take_suffix(slot);
        if !tail.is_empty() {
            let suffix = capture_run(
                turn,
                &shards[tail],
                Some((spill, slot, stream)),
                failed,
                team,
                None,
            )?;
            return Ok((part, Some(suffix)));
        }
    }
    Ok((part, None))
}

/// One capture thread's run of shards of the database at place `db`: [`freeze`]'s,
/// with writes held. `turn`: its capture has one (`on_disk`).
/// It stops at the next shard once another thread has failed (`failed`).
fn capture_run(
    turn: bool,
    run: &[&store::Shard],
    spill: Option<(&Spill, usize, &mut SpillStream)>,
    failed: &std::sync::atomic::AtomicBool,
    team: Option<(&std::sync::atomic::AtomicUsize, usize)>,
    remaining: Option<&parking_lot::Mutex<std::ops::Range<usize>>>,
) -> std::io::Result<FrozenPart> {
    let slots = team.map_or(1, |(_, slots)| slots);
    let split = slots > 1;
    // Sample once per run. Rounding up the shards per run can leave
    // fewer runs than slots. With a slot free, start the writer right
    // away even if every actual run is still scanning.
    let all_slots_scanning = team.is_some_and(|(scanning, slots)| {
        slots >= 4 && scanning.load(std::sync::atomic::Ordering::Relaxed) == slots
    });
    let mut deferred = Vec::new();
    let mut strings = Vec::new();
    let mut encoded = SpillingBuf::new(spill);
    let mut sketches = Vec::new();
    let mut timed = Vec::new();
    let mut on_disk = on_disk::Kept::default();
    let mut counted = crate::memory_use::NotCounted::default();
    let mut series_links = SeriesLinks::default();
    for shard in run {
        if remaining.is_some_and(|range| range.lock().next().is_none()) {
            break;
        }
        if failed.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "another capture thread failed",
            ));
        }
        let map = read_lock!(shard);
        strings.reserve(map.len());
        // The strings' holds are all of a shard's keys at most: counted
        // here, not for each key.
        counted.set(part_bytes(&strings, &sketches, &timed, &on_disk));
        for entry in map.entries() {
            match entry.value() {
                // Eight bytes and a count: no copy of the key, nor of the
                // bytes, nor of its time to live.
                ValueRef::String(_) => strings.push(entry.hold()),
                // Nor does it wait for the disk.
                ValueRef::OnDisk(_) => {
                    if !turn {
                        return Err(on_disk::no_turn());
                    }
                    on_disk.push(&entry);
                    counted.set(part_bytes(&strings, &sketches, &timed, &on_disk));
                }
                // A sketch kept out of eviction is written as the values
                // below are, with its mark.
                ValueRef::Sketch(sketch) if !entry.blessed() => {
                    let copy = sketch.read().clone();
                    sketches.push((Key::from(entry.key()), copy));
                    if let Some(at) = entry.expires() {
                        timed.push((Key::from(entry.key()), at));
                    }
                    counted.set(part_bytes(&strings, &sketches, &timed, &on_disk));
                }
                other => {
                    if split && let ValueRef::SortedSet(zset) = other {
                        large_collection::sorted_set(
                            &entry,
                            &zset.read(),
                            &mut encoded,
                            &mut deferred,
                        )?;
                    } else if split && let ValueRef::List(list) = other {
                        let guard = list.read();
                        encoded.batch_list = all_slots_scanning && guard.is_packed();
                        large_collection::list(
                            &entry,
                            &guard,
                            &mut encoded,
                            &mut deferred,
                            slots,
                            failed,
                        )?;
                        encoded.batch_list = false;
                    } else if split && let ValueRef::Hash(hash) = other {
                        large_collection::hash(&entry, &hash.read(), &mut encoded, &mut deferred)?;
                    } else {
                        write_kdb_entry_noting(
                            &mut encoded,
                            entry.key(),
                            other,
                            entry.blessed(),
                            &mut series_links,
                        )?;
                    }
                    if let Some(at) = entry.expires() {
                        timed.push((Key::from(entry.key()), at));
                        counted.set(part_bytes(&strings, &sketches, &timed, &on_disk));
                    }
                }
            }
        }
    }
    let (encoded, encoded_counted) = encoded.finish()?;
    counted.absorb(encoded_counted);
    Ok(FrozenPart {
        deferred,
        strings,
        encoded,
        sketches,
        timed,
        on_disk,
        counted,
        series_links,
    })
}

/// The bytes of a string [`freeze`] held.
fn frozen_string(entry: &store::EntryRef) -> &[u8] {
    match entry.value() {
        ValueRef::String(bytes) => bytes.as_bytes(),
        _ => unreachable!("only strings are held"),
    }
}

impl FrozenDataset {
    /// Written only as long as `wanted` says so, asked now and then: it fails
    /// once it is not. For a full sync, whose replica may have left: its next
    /// one would be laid out in memory beside this.
    pub fn while_wanted(mut self, wanted: impl Fn() -> bool + Send + 'static) -> Self {
        self.wanted = Some(Box::new(wanted));
        self
    }

    /// Lay the captured dataset out as a KDB image.
    #[allow(dead_code)]
    pub fn into_payload(self) -> std::io::Result<Vec<u8>> {
        self.into_image().map(|(image, _)| image)
    }

    /// Lay the captured dataset out as a KDB image, which is not counted
    /// against `maxmemory` while the second part lives: a full sync's or a
    /// backup's image, which deleting keys does not give back (#284).
    pub fn into_image(self) -> std::io::Result<(Vec<u8>, crate::memory_use::NotCounted)> {
        self.into_image_as(false)
    }

    /// [`Self::into_image`], compressed if `compressed` is set (#879). A
    /// compressed image is compressed as it is laid out: the image whole is
    /// never in memory, only what it compresses to, counted as it grows.
    pub fn into_image_as(
        mut self,
        compressed: bool,
    ) -> std::io::Result<(Vec<u8>, crate::memory_use::NotCounted)> {
        if compressed {
            let on_disk = self.resolve()?;
            let mut writer = blocks::BlockWriter::new(CapturedBuf::default())?;
            self.write_to(&mut writer, on_disk)?;
            let (_, _, out) = writer.finish()?;
            return Ok(out.finish());
        }
        let strings_bytes: usize = self
            .dbs
            .iter()
            .flat_map(|db| db.strings.iter().flatten())
            .map(|e| e.key().len() + frozen_string(e).len() + 9)
            .sum();
        let encoded_bytes: usize = self
            .dbs
            .iter()
            .flat_map(|db| db.encoded.iter())
            .map(EncodedPart::len)
            .sum();
        let sketch_bytes: u64 = self
            .dbs
            .iter()
            .flat_map(|db| db.sketches.iter().flatten())
            .map(|(key, sketch)| 4 + key.len() as u64 + 1 + sketch.kdb_len())
            .sum();
        let on_disk_bytes: usize = self.dbs.iter().map(|db| db.on_disk.image_bytes()).sum();
        // Asked for, not assumed: the image of a large dataset may not be
        // had, and then the full sync or backup fails, not the process.
        let want = (16 + strings_bytes + encoded_bytes + self.index_section.len())
            .saturating_add(on_disk_bytes)
            .saturating_add(4 * self.dbs.len())
            .saturating_add(usize::try_from(sketch_bytes).unwrap_or(usize::MAX))
            .saturating_add(self.series_links.section().map_or(0, |magic| magic.len()));
        let mut out = Vec::new();
        out.try_reserve_exact(want).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::OutOfMemory,
                format!("not enough memory for a snapshot image of {want} bytes"),
            )
        })?;
        let mut not_counted = crate::memory_use::NotCounted::new(out.capacity());
        let before = out.capacity();
        let written = self
            .resolve()
            .and_then(|on_disk| self.write_to(&mut out, on_disk));
        if let Err(e) = written {
            // Freed first, and counted again after (see
            // `EncodedPart::write_to`).
            drop(out);
            drop(not_counted);
            return Err(e);
        }
        // Grown past what was reckoned (the sections after the keys).
        not_counted.add(out.capacity().saturating_sub(before));
        Ok((out, not_counted))
    }

    /// Write the image to `path`, made durable, under that name. The image is
    /// written as it is laid out, not gathered in memory first: for a dump of
    /// the whole dataset that would be the dataset over again.
    ///
    /// Compressed with `rdbcompression yes` (#879; `no` is the default): on this
    /// thread and the compression threads (see [`blocks::BlockWriter`]),
    /// never the serving threads.
    ///
    /// For `dump.kdb`: if the storage tier keeps snapshots, the values on disk
    /// stay there, and the file names where they are. The snapshot that has them
    /// is returned, for [`on_disk::installed`] once the file is in its place.
    pub fn write_file(
        mut self,
        path: &str,
    ) -> std::io::Result<Option<crate::tier::capture::SnapshotId>> {
        let started = std::time::Instant::now();
        let mut on_disk = self.resolve()?;
        let snapshot = on_disk.publish()?;
        if snapshot.is_some() {
            crate::aof::failpoint("snapshot-published");
        }
        let raw = PacedFile::new(File::create(path)?);
        let mut file = BufWriter::with_capacity(1 << 20, raw);
        if let Some(snapshot) = snapshot {
            on_disk.write_places(snapshot, &mut file, &mut self.not_counted)?;
        }
        let compressed = blocks::enabled();
        let (image, written) = if compressed {
            let mut writer = blocks::BlockWriter::new(&mut file)?;
            self.write_to(&mut writer, on_disk)?;
            let (image, written, _) = writer.finish()?;
            (image, written)
        } else {
            let mut counted = CountingWriter {
                out: &mut file,
                bytes: 0,
            };
            self.write_to(&mut counted, on_disk)?;
            (counted.bytes, counted.bytes)
        };
        file.flush()?;
        file.get_ref().sync_all()?;
        blocks::record_saved(image, written);
        if compressed {
            log_info!(
                "Snapshot written: {image} bytes of image in {written} bytes, compressed {:.2}x \
                 (rdbcompression yes), in {} ms",
                image as f64 / written.max(1) as f64,
                started.elapsed().as_millis()
            );
        } else {
            log_info!(
                "Snapshot written: {image} bytes, not compressed (rdbcompression no), in {} ms",
                started.elapsed().as_millis()
            );
        }
        Ok(snapshot)
    }

    /// Find out where the values on disk are ([`on_disk::resolve`]): once, before
    /// anything is written, as the turn is given back then.
    fn resolve(&mut self) -> std::io::Result<on_disk::Resolved> {
        // Captured, with writes going on again: a test writes over and
        // deletes keys the capture holds here.
        crate::aof::failpoint("snapshot-writing");
        let on_disk = self
            .dbs
            .iter_mut()
            .map(|db| std::mem::take(&mut db.on_disk));
        let resolved = on_disk::resolve(
            std::mem::take(&mut self.turn),
            on_disk.collect(),
            &mut self.not_counted,
            self.wanted.as_ref(),
        )?;
        crate::aof::failpoint("snapshot-resolved");
        Ok(resolved)
    }

    fn write_to(
        mut self,
        out: &mut impl Write,
        mut on_disk: on_disk::Resolved,
    ) -> std::io::Result<()> {
        write_kdb_header(out, self.dbs.len() as u32)?;
        // The times to live of the strings, for the expiry section after
        // the keys: each string's hold goes as soon as it is written, so
        // that a key written over or deleted since the capture is freed
        // then, not when the whole image is (#284).
        let mut timed_strings: Vec<Vec<(Key, u64)>> = Vec::with_capacity(self.dbs.len());
        // What a spilled piece is read back into, [`SPILL_PART`] at most.
        let mut spills = std::mem::take(&mut self.spills);
        let mut read = Vec::new();
        for (at, db) in self.dbs.iter_mut().enumerate() {
            let mut timed = Vec::new();
            // What `timed` takes, counted as it grows: it is made here
            // (#848), and freed with the capture.
            let mut timed_counted = 0usize;
            for part in std::mem::take(&mut db.strings) {
                still_wanted(self.wanted.as_ref())?;
                let held = part.capacity() * std::mem::size_of::<store::EntryRef>();
                let mut since_asked = 0;
                for entry in part {
                    // A part may be every string there is.
                    since_asked += ENTRY_COST + frozen_string(&entry).len();
                    if since_asked >= ASKED_EVERY_BYTES {
                        since_asked = 0;
                        still_wanted(self.wanted.as_ref())?;
                    }
                    write_key(out, entry.key())?;
                    if entry.blessed() {
                        out.write_all(&[TAG_BLESSED])?;
                    }
                    out.write_all(&[TAG_STRING])?;
                    write_bytes(out, frozen_string(&entry))?;
                    if let Some(at) = entry.expires() {
                        timed.push((Key::from(entry.key()), at));
                        let now = timed.capacity() * std::mem::size_of::<(Key, u64)>();
                        if now != timed_counted {
                            self.not_counted.add(now - timed_counted);
                            timed_counted = now;
                        }
                    }
                }
                // The holds' vector is freed here: no longer counted.
                self.not_counted.release(held);
            }
            // Counted as it grows too: the reads of those on disk may take long.
            let mut timed_more = crate::memory_use::NotCounted::default();
            on_disk.write(
                at,
                out,
                &mut self.not_counted,
                self.wanted.as_ref(),
                |key, at| {
                    timed.push((Key::from(key), at));
                    let now = timed.capacity() * std::mem::size_of::<(Key, u64)>();
                    if now != timed_counted {
                        timed_more.add(now - timed_counted);
                        timed_counted = now;
                    }
                },
            )?;
            self.not_counted.absorb(timed_more);
            timed_strings.push(timed);
            // Each piece held in memory goes as soon as it is written, and
            // each spilled one's blocks (#825).
            for encoded in std::mem::take(&mut db.encoded) {
                still_wanted(self.wanted.as_ref())?;
                encoded.write_to(out, &mut spills, &mut self.not_counted, &mut read)?;
            }
            // Each copy goes as soon as it is written, as each string's
            // hold does.
            for part in std::mem::take(&mut db.sketches) {
                still_wanted(self.wanted.as_ref())?;
                let copies = part.capacity() * std::mem::size_of::<(Key, crate::sketch::Sketch)>();
                for (key, sketch) in part {
                    write_key(out, key.as_bytes())?;
                    out.write_all(&[crate::sketch::TAG_SKETCH])?;
                    crate::sketch::write_kdb(out, &sketch)?;
                }
                self.not_counted.release(copies);
            }
            write_kdb_db_end(out)?;
        }
        // The times to live and the function libraries before the index
        // sections: a reader that cannot read one of those (they are read
        // best-effort) stops there, and what comes after it is lost. Read in
        // any order (`read_image` finds each section by its magic), as 1.2.0
        // reads them too.
        self.write_expiries(out, &timed_strings)?;
        still_wanted(self.wanted.as_ref())?;
        write_kdb_functions_section(out, self.functions.as_deref())?;
        out.write_all(&self.index_section)?;
        out.write_all(&self.alias_section)?;
        out.write_all(&self.language_section)?;
        out.write_all(&self.score_section)?;
        out.write_all(&self.nofreqs_section)?;
        out.write_all(&self.filter_section)?;
        let held = self.order_section.bytes();
        std::mem::take(&mut self.order_section).write(out, &mut self.not_counted)?;
        self.not_counted.release(held);
        self.series_links.write_section(out)
    }
}

impl FrozenDataset {
    /// The expiry section ([`write_kdb_expiry_maps`]'s layout), from the
    /// times the capture took with the keys: `strings`, those of each
    /// database's strings, taken as they were written.
    fn write_expiries(
        &self,
        out: &mut impl Write,
        strings: &[Vec<(Key, u64)>],
    ) -> std::io::Result<()> {
        let counts: Vec<usize> = self
            .dbs
            .iter()
            .zip(strings)
            .map(|(db, strings)| strings.len() + db.timed.iter().map(Vec::len).sum::<usize>())
            .collect();
        if counts.iter().all(|&n| n == 0) {
            return Ok(());
        }
        out.write_all(KDB_EXPIRY_MAGIC)?;
        out.write_all(&(self.dbs.len() as u32).to_le_bytes())?;
        for ((db, strings), count) in self.dbs.iter().zip(strings).zip(counts) {
            out.write_all(&(count as u32).to_le_bytes())?;
            for (n, (key, at)) in strings.iter().chain(db.timed.iter().flatten()).enumerate() {
                if n % ASKED_EVERY_TIMES == 0 {
                    still_wanted(self.wanted.as_ref())?;
                }
                write_bytes(out, key.as_bytes())?;
                out.write_all(&at.to_le_bytes())?;
            }
        }
        Ok(())
    }
}

/// The index schema section without the HNSW graph section.
fn write_kdb_index_schemas_only(
    w: &mut impl Write,
    index_store: Option<&crate::vector::IndexStore>,
) -> io::Result<()> {
    let Some(store) = index_store else {
        return Ok(());
    };
    let guard = store.read();
    let defs: Vec<&crate::vector::IndexDef> = guard
        .iter()
        .filter(|(key, def)| !crate::vector::is_alias(key, def))
        .map(|(_, def)| def)
        .collect();
    if defs.is_empty() {
        return Ok(());
    }
    w.write_all(KDB_INDEX_MAGIC)?;
    w.write_all(&(defs.len() as u32).to_le_bytes())?;
    for def in defs {
        write_index_schema(w, def)?;
    }
    Ok(())
}

/// Trailer of a `DUMP` payload: a 2-byte format version, then the CRC64 of
/// everything before it.
const DUMP_VERSION: [u8; 2] = [0x0a, 0x00];

thread_local! {
    /// Set while [`dump_payload`] writes: a time series is written without
    /// its compaction rules and source.
    static IN_DUMP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`IN_DUMP`], while this lives.
struct InDump(bool);

impl InDump {
    fn begin() -> Self {
        InDump(IN_DUMP.replace(true))
    }
}

impl Drop for InDump {
    fn drop(&mut self) {
        IN_DUMP.set(self.0);
    }
}

/// The key a value is filed under inside a one-entry KDB image. Any non-empty
/// name will do — an empty one is the format's end-of-database marker.
const DUMP_IMAGE_KEY: &str = "v";

/// Serialise one value as a `DUMP` payload: what `DUMP` returns, `RESTORE`
/// accepts, and `MIGRATE` sends.
///
/// Most types use the compact per-value encoding. The two it does not cover —
/// time series and vector sets — are wrapped as a one-entry KDB image instead,
/// so every type can be dumped, restored and migrated. `RESTORE` tells the two
/// forms apart by the image's magic.
pub fn dump_payload(value: &KiviDBValue) -> io::Result<Vec<u8>> {
    // The probabilistic types are dumped as Redis dumps them, so that Redis
    // can restore them too; `RESTORE` here reads both.
    // A copy (its layers shared, so no bytes are copied), and no guard held
    // while the payload is laid out and its CRC taken.
    if let KiviDBValue::Sketch(sketch) = value {
        let copy = sketch.read().clone();
        if crate::sketch::redis_module::dumps_as_redis(&copy) {
            return crate::sketch::redis_module::dump_payload(&copy);
        }
    }
    // A time series goes without its links to other series, its compaction
    // rules and the series it is a compaction of, as RedisTimeSeries leaves
    // them out of a `DUMP`: they name keys, which the payload may be
    // restored beside, under another name or on another server. Restored
    // with them, a series fed a compaction that had a source of its own
    // (#593). Its samples, settings and labels go. An atomic slot migration
    // sends the rules among the keys it moves as `TS.CREATERULE`s.
    //
    // A vector set goes as a snapshot writes it: an f32 one as 1.2 wrote
    // it, so a 1.2 node restores it (a slot migration in a rolling upgrade),
    // and a `NOQUANT` one loses that choice, as through a reload.
    //
    // These payloads are KiviDB's own: Redis writes vector sets and series
    // as module values, which neither side reads from the other.
    let _in_dump = InDump::begin();
    let mut out = Vec::new();
    if serialize_value(value, &mut out).is_err() {
        out.clear();
        write_kdb_header(&mut out, 1)?;
        write_kdb_entry(&mut out, DUMP_IMAGE_KEY, value.view())?;
        write_kdb_db_end(&mut out)?;
    }
    let crc = crc64_digest(&out);
    out.extend_from_slice(&DUMP_VERSION);
    out.extend_from_slice(&crc.to_le_bytes());
    Ok(out)
}

thread_local! {
    /// Set while [`dump_payload_to_move`] writes a payload.
    static WHOLE_SERIES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`dump_payload`] for a time series an atomic slot migration moves with
/// its compactions: it goes with the samples it holds for them alone
/// (`TsInner::visible_from`), as the migration makes its rules again on the
/// destination.
pub fn dump_payload_to_move(value: &KiviDBValue) -> io::Result<Vec<u8>> {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            WHOLE_SERIES.set(false);
        }
    }
    WHOLE_SERIES.set(true);
    let _reset = Reset;
    dump_payload(value)
}

/// Parse a `DUMP` payload back into a value. `None` if the payload is
/// truncated, fails its checksum, or does not decode.
///
/// Two kinds are read: KiviDB's own, and Redis's, so that data can be moved
/// in from Redis with `DUMP`/`RESTORE` or `MIGRATE` (and the tools built on
/// them). Their checksums tell them apart: KiviDB's covers the value, Redis's
/// the value and the 2-byte version after it. The version alone would not:
/// Redis 7.0 writes RDB version 10, the number KiviDB's payloads carry.
///
/// The checksum is verified. It used to be stripped unread, so a payload
/// corrupted in transit — or simply wrong — was handed to the decoder as-is.
#[cfg_attr(not(test), allow(dead_code))]
pub fn restore_payload(payload: &[u8]) -> Option<KiviDBValue> {
    restore_payload_checked(payload).ok()
}

/// Why a `RESTORE` payload was refused, in Redis's words.
#[derive(Debug, PartialEq, Eq)]
pub enum RestoreError {
    /// The trailer is not one this server reads.
    VersionOrChecksum,
    /// The trailer is, and what it seals is not a value.
    BadData,
    /// The trailer is, and what it seals is a value of a type, or in an
    /// encoding, that KiviDB does not hold: why, in words.
    Unsupported(String),
}

impl RestoreError {
    pub fn message(&self) -> std::borrow::Cow<'static, str> {
        match self {
            RestoreError::VersionOrChecksum => {
                "ERR DUMP payload version or checksum are wrong".into()
            }
            RestoreError::BadData => "ERR Bad data format".into(),
            RestoreError::Unsupported(why) => format!("ERR Bad data format: {why}").into(),
        }
    }
}

/// Whether a `DUMP` payload may hold a probabilistic value: one whose value
/// is a module's in Redis's encoding (`RDB_TYPE_MODULE_2`), or a sketch in
/// KiviDB's; or a Redis 8.12 bitmap, which takes its whole length here.
/// Only those are asked what they allocate before a `RESTORE` runs
/// (`sketch::room`).
pub fn payload_may_hold_sketch(payload: &[u8]) -> bool {
    matches!(
        payload.first(),
        Some(&7) | Some(&crate::sketch::TAG_SKETCH) | Some(&33)
    )
}

/// `value` as a record of the storage tier holds it (`tier`): as this server
/// writes it, whole. A [`dump_payload`] of a sketch is in Redis's encoding,
/// which leaves out what Redis does not have. No checksum: the record has one.
pub fn record_of(value: &KiviDBValue) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    if let KiviDBValue::Stream(stream) = value {
        let stream = stream.read();
        if stream.groups.values().any(|group| !group.active.is_empty()) {
            // Not in a snapshot, as it is not kept over a restart.
            out.push(RECORD_WITH_ACTIVE);
            write_active(&mut out, &stream)?;
        }
    }
    if let KiviDBValue::TimeSeries(series) = value {
        let trimmed_to = series.read().trimmed_to;
        if trimmed_to != 0 {
            // Not in a snapshot either.
            out.push(RECORD_WITH_TRIMMED);
            out.extend_from_slice(&trimmed_to.to_le_bytes());
        }
    }
    let seed = match value {
        KiviDBValue::Set(set) => set.read().table().map(|table| table.seed()),
        KiviDBValue::SortedSet(set) => set.read().table().map(|table| table.seed()),
        KiviDBValue::Hash(hash) => hash.read().table().map(|table| table.seed()),
        KiviDBValue::SetEx(set) => set.read().members.table().map(|table| table.seed()),
        KiviDBValue::HashEx(hash) => hash.read().fields.table().map(|table| table.seed()),
        _ => None,
    };
    if let Some(seed) = seed {
        out.push(RECORD_WITH_SEED);
        seed.0
            .iter()
            .for_each(|part| out.extend_from_slice(&part.to_le_bytes()));
    }
    let start = out.len();
    if serialize_value(value, &mut out).is_err() {
        // A type without a compact encoding: a snapshot of the one key.
        out.truncate(start);
        write_kdb_header(&mut out, 1)?;
        write_kdb_entry(&mut out, DUMP_IMAGE_KEY, value.view())?;
        write_kdb_db_end(&mut out)?;
    }
    Ok(out)
}

/// A record that begins with what a set's table hashes with, four u64: a scan of
/// it goes on where it was.
const RECORD_WITH_SEED: u8 = 0xF6;

/// A record that begins with a time series' `trimmed_to` (u64).
const RECORD_WITH_TRIMMED: u8 = 0xF4;

/// A record that begins with when the consumers of a stream's groups were last
/// handed entries ([`write_active`]): a byte no value begins with.
const RECORD_WITH_ACTIVE: u8 = 0xF5;

/// `ConsumerGroup::active` of each group that has any: how many groups, and for
/// each its name, how many consumers, and their names and times.
fn write_active(w: &mut impl Write, stream: &StreamInner) -> io::Result<()> {
    let groups = || stream.groups.iter().filter(|(_, g)| !g.active.is_empty());
    w.write_all(&(groups().count() as u32).to_le_bytes())?;
    for (name, group) in groups() {
        write_bytes(w, name.as_bytes())?;
        w.write_all(&(group.active.len() as u32).to_le_bytes())?;
        for (consumer, at) in &group.active {
            write_bytes(w, consumer.as_bytes())?;
            w.write_all(&at.to_le_bytes())?;
        }
    }
    Ok(())
}

/// The value in a record of [`record_of`] as an entry of a snapshot has it, if it
/// is there so: `None` if it has to be decoded.
fn as_saved(record: &[u8]) -> Option<&[u8]> {
    match record.first()? {
        &RECORD_WITH_SEED => as_saved(record.get(1 + 32..)?),
        &RECORD_WITH_ACTIVE | &RECORD_WITH_TRIMMED => None,
        _ => (!record.starts_with(KDB_MAGIC)).then_some(record),
    }
}

/// The value [`record_of`] wrote. A field or a member whose deadline has passed
/// since is there still: its removal is `field_expiry`'s, which says it went.
pub fn value_of_record(record: &[u8]) -> Option<KiviDBValue> {
    let _kept = crate::expiry::hold_of(false, true);
    if let Some(rest) = record.strip_prefix(&[RECORD_WITH_TRIMMED]) {
        let (trimmed_to, rest) = rest.split_first_chunk::<8>()?;
        let value = restore_kividb_payload(rest)?;
        if let KiviDBValue::TimeSeries(series) = &value {
            series.write().trimmed_to = u64::from_le_bytes(*trimmed_to);
        }
        return Some(value);
    }
    if let Some(rest) = record.strip_prefix(&[RECORD_WITH_SEED]) {
        let (seed, rest) = rest.split_first_chunk::<32>()?;
        let part = |i: usize| u64::from_le_bytes(seed[i * 8..][..8].try_into().unwrap());
        let seed = crate::collection_table::Seed([0, 1, 2, 3].map(part));
        return crate::collection_table::seeded(seed, || restore_kividb_payload(rest));
    }
    let Some(mut rest) = record.strip_prefix(&[RECORD_WITH_ACTIVE]) else {
        return restore_kividb_payload(record);
    };
    fn take<'a>(rest: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (taken, left) = rest.split_at_checked(n)?;
        *rest = left;
        Some(taken)
    }
    let number = |rest: &mut &[u8]| {
        let bytes = take(rest, 4)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
    };
    let mut active = Vec::new();
    for _ in 0..number(&mut rest)? {
        let len = number(&mut rest)?;
        let group = take(&mut rest, len)?;
        for _ in 0..number(&mut rest)? {
            let len = number(&mut rest)?;
            let consumer = take(&mut rest, len)?;
            let at = u64::from_le_bytes(take(&mut rest, 8)?.try_into().ok()?);
            active.push((group, consumer, at));
        }
    }
    let value = restore_kividb_payload(rest)?;
    if let KiviDBValue::Stream(stream) = &value {
        let mut stream = stream.write();
        for (group, consumer, at) in active {
            let name = crate::types::StreamName::from(group);
            let group = stream.groups.get_mut(&name)?;
            let consumer = crate::types::StreamName::from(consumer);
            group.active.insert(consumer, at);
        }
    }
    Some(value)
}

pub fn restore_payload_checked(payload: &[u8]) -> Result<KiviDBValue, RestoreError> {
    if payload.len() < 10 {
        return Err(RestoreError::VersionOrChecksum);
    }
    let (data, trailer) = payload.split_at(payload.len() - 10);
    if trailer[..2] == DUMP_VERSION && crc64_digest(data).to_le_bytes() == trailer[2..] {
        return restore_kividb_payload(data).ok_or(RestoreError::BadData);
    }
    let (versioned, crc) = payload.split_at(payload.len() - 8);
    let version = u16::from_le_bytes([trailer[0], trailer[1]]);
    // A zero checksum is none, as Redis writes with checksums off.
    let sealed = crc == [0u8; 8] || redis_crc64(versioned).to_le_bytes() == crc;
    if let Some(dialect) = rdb_dialect::of_dump_version(version)
        && sealed
    {
        // A Redis 8.12 bitmap longer than a KiviDB string is refused saying
        // so.
        if dialect == rdb_dialect::Dialect::Redis
            && let Some(&type_id) = data.first()
            && !rdb_extensions::is_dragonfly_type(version, type_id)
            && let Some(why) =
                rdb_812::refuse_payload(data).or_else(|| rdb_812::refuse_type(type_id, version))
        {
            return Err(RestoreError::Unsupported(why));
        }
        return restore_redis_payload(data, dialect, version).ok_or(RestoreError::BadData);
    }
    Err(RestoreError::VersionOrChecksum)
}

/// Redis's CRC64, which seals the `DUMP` payloads Redis writes (`crc64.c`:
/// the Jones polynomial, reflected, from 0, with no final XOR). Its check
/// value, the sum of `123456789`, is `0xe9c6d914c4b8d9ca`.
pub fn redis_crc64(data: &[u8]) -> u64 {
    // The Jones polynomial 0xad93d23594c935a9, bit-reversed for the
    // least-significant-bit-first loop.
    const POLY: u64 = 0x95ac_9329_ac4b_c9b5;
    let mut crc: u64 = 0;
    for &byte in data {
        crc ^= u64::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ POLY
            } else {
                crc >> 1
            };
        }
    }
    crc
}

/// A value as Redis's or Valkey's `DUMP` serialises it: its RDB type, then
/// the value in the RDB encoding of that type, which the `dump.rdb` loader
/// reads. Every byte must belong to the value.
///
/// Dragonfly's payloads may hold its own types (`rdb_extensions`), and
/// KeyDB's end with an `mvcc-tstamp` aux field after the value, which is
/// read past: it is KeyDB's version of the value for its active replication.
fn restore_redis_payload(
    data: &[u8],
    dialect: rdb_dialect::Dialect,
    version: u16,
) -> Option<KiviDBValue> {
    let (&type_id, mut rest) = data.split_first()?;
    let value = if rdb_extensions::is_dragonfly_type(version, type_id) {
        rdb_extensions::read_dragonfly_value(&mut rest, None, type_id).ok()??
    } else {
        rdb_dialect::read_value(&mut rest, type_id, dialect).ok()??
    };
    let rest = rdb_extensions::strip_keydb_mvcc(rest)?;
    rest.is_empty().then_some(value)
}

/// Library sources from a Redis `FUNCTION DUMP` payload.
///
/// Redis writes one `RDB_OPCODE_FUNCTION2` byte and one RDB string per
/// library, then the same version-and-CRC trailer as a `DUMP` payload.
#[cfg(feature = "lua")]
pub(crate) fn redis_function_dump_sources(payload: &[u8]) -> Option<Vec<String>> {
    const RDB_OPCODE_FUNCTION2: u8 = 0xf5;

    if payload.len() < 10 {
        return None;
    }
    let (data, trailer) = payload.split_at(payload.len() - 10);
    let (versioned, crc) = payload.split_at(payload.len() - 8);
    let version = u16::from_le_bytes([trailer[0], trailer[1]]);
    if rdb_dialect::of_dump_version(version).is_none()
        || redis_crc64(versioned).to_le_bytes() != crc
    {
        return None;
    }

    let mut rest = data;
    let mut sources = Vec::new();
    while let Some((&opcode, after_opcode)) = rest.split_first() {
        if opcode != RDB_OPCODE_FUNCTION2 {
            return None;
        }
        rest = after_opcode;
        sources.push(String::from_utf8(rdb_read_string(&mut rest).ok()?).ok()?);
    }
    (!sources.is_empty()).then_some(sources)
}

/// A value as KiviDB's own `DUMP` serialises it.
fn restore_kividb_payload(data: &[u8]) -> Option<KiviDBValue> {
    if data.starts_with(KDB_MAGIC) {
        load_snapshot_from(data)
            .ok()?
            .dbs
            .into_iter()
            .next()?
            .into_values()
            .next()
    } else {
        deserialize_value(data)
    }
}

/// Serialize a single KiviDBValue to bytes (without file header or key prefix).
/// The format matches what write_snapshot writes per-value, minus the key bytes.
pub fn serialize_value(value: &KiviDBValue, out: &mut Vec<u8>) -> std::io::Result<()> {
    use std::io::Write;
    match value {
        KiviDBValue::String(bytes) => {
            out.write_all(&[TAG_STRING])?;
            write_bytes_vec(out, bytes)?;
        }
        KiviDBValue::List(arc) => {
            out.write_all(&[TAG_LIST])?;
            let inner = arc.read();
            out.write_all(&(inner.len() as u32).to_le_bytes())?;
            for item in inner.iter() {
                write_bytes_vec(out, &item)?;
            }
        }
        KiviDBValue::Hash(arc) => {
            out.write_all(&[TAG_HASH])?;
            write_hash_fields(out, &arc.read())?;
        }
        KiviDBValue::Set(arc) => {
            out.write_all(&[TAG_SET])?;
            let inner = arc.read();
            out.write_all(&(inner.len() as u32).to_le_bytes())?;
            let mut written = Ok(());
            inner.for_each(|member| {
                if written.is_ok() {
                    written = write_bytes_vec(out, member);
                }
            });
            written?;
        }
        KiviDBValue::SortedSet(arc) => {
            out.write_all(&[TAG_SORTEDSET])?;
            let inner = arc.read();
            out.write_all(&(inner.len() as u32).to_le_bytes())?;
            for (member, score) in inner.iter() {
                write_bytes_vec(out, &member)?;
                out.write_all(&score.to_bits().to_le_bytes())?;
            }
        }
        KiviDBValue::Stream(arc) => {
            write_stream_value(out, &arc.read())?;
        }
        KiviDBValue::Json(arc) => {
            out.write_all(&[TAG_JSON])?;
            let s = arc.read().to_string();
            write_bytes_vec(out, s.as_bytes())?;
        }
        // No compact encoding: `dump_payload` writes these as a one-entry
        // KDB image, in the snapshot's encoding.
        KiviDBValue::TimeSeries(_) | KiviDBValue::VectorSet(_) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "time series and vector sets have no compact encoding",
            ));
        }
        // `dump_payload` writes these itself, in Redis's format.
        KiviDBValue::Sketch(_) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "probabilistic values have no compact encoding",
            ));
        }
        KiviDBValue::Array(arc) => {
            // A plain sparse map plus two scalars.
            out.write_all(&[TAG_ARRAY])?;
            let inner = arc.read();
            out.write_all(&(inner.entries.len() as u32).to_le_bytes())?;
            for (idx, val) in inner.entries.iter() {
                out.write_all(&idx.to_le_bytes())?;
                write_bytes_vec(out, val)?;
            }
            out.write_all(&inner.next_insert.to_le_bytes())?;
            out.write_all(&inner.ring_size.unwrap_or(0).to_le_bytes())?;
        }
        KiviDBValue::HashEx(arc) => {
            out.write_all(&[TAG_HASH_EX])?;
            let inner = arc.read();
            write_hash_fields(out, &inner.fields)?;
            out.write_all(&(inner.expiries.len() as u32).to_le_bytes())?;
            for (field, at) in inner.expiries.iter() {
                write_bytes_vec(out, &crate::hash_fields::saved_name(field))?;
                out.write_all(&at.to_le_bytes())?;
            }
        }
        KiviDBValue::SetEx(arc) => write_set_ex(out, &arc.read())?,
    }
    Ok(())
}

/// Helper: write length-prefixed bytes into a Vec<u8>.
fn write_bytes_vec(out: &mut Vec<u8>, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    out.write_all(&(data.len() as u32).to_le_bytes())?;
    out.write_all(data)
}

/// Deserialize a single value from bytes (the inverse of serialize_value).
/// Returns None if the data is malformed.
pub fn deserialize_value(data: &[u8]) -> Option<KiviDBValue> {
    if data.is_empty() {
        return None;
    }
    let tag = data[0];
    let payload = &data[1..];

    match tag {
        TAG_STRING => {
            let bytes = read_bytes_slice(payload, 0)?.0;
            Some(KiviDBValue::String(SharedBytes::from(bytes)))
        }
        TAG_LIST => {
            if payload.len() < 4 {
                return None;
            }
            let count = u32::from_le_bytes(payload[..4].try_into().ok()?) as usize;
            let mut pos = 4usize;
            let mut list = ListValues::builder(hint(count));
            for _ in 0..count {
                let (bytes, next) = read_bytes_slice(payload, pos)?;
                list.push_loaded(bytes).ok()?;
                pos = next;
            }
            Some(KiviDBValue::List(Arc::new(parking_lot::RwLock::new(
                list.finish(),
            ))))
        }
        TAG_ARRAY => {
            if payload.len() < 4 {
                return None;
            }
            let count = u32::from_le_bytes(payload[..4].try_into().ok()?) as usize;
            let mut pos = 4usize;
            let mut arr = crate::types::ArrayInner::new();
            for _ in 0..count {
                let idx = u64::from_le_bytes(payload.get(pos..pos + 8)?.try_into().ok()?);
                pos += 8;
                if idx > crate::types::ARRAY_MAX_INDEX {
                    return None;
                }
                let (bytes, next) = read_bytes_slice(payload, pos)?;
                arr.set(idx, Arc::from(bytes));
                pos = next;
            }
            arr.next_insert = u64::from_le_bytes(payload.get(pos..pos + 8)?.try_into().ok()?);
            pos += 8;
            let ring = u64::from_le_bytes(payload.get(pos..pos + 8)?.try_into().ok()?);
            arr.ring_size = if ring == 0 { None } else { Some(ring) };
            Some(KiviDBValue::Array(Arc::new(parking_lot::RwLock::new(arr))))
        }
        TAG_HASH => {
            if payload.len() < 4 {
                return None;
            }
            let count = u32::from_le_bytes(payload[..4].try_into().ok()?) as usize;
            let mut pos = 4usize;
            // The payload's word for the count: a hint, no more (`hint`).
            let mut map = crate::types::HashFields::with_capacity(hint(count));
            let mut collisions = crate::hash_fields::Collisions::default();
            for _ in 0..count {
                let (field_bytes, next) = read_bytes_slice(payload, pos)?;
                let field = crate::hash_fields::loaded_name(field_bytes)?;
                let (val_bytes, next2) = read_bytes_slice(payload, next)?;
                // Two spellings of one field: not a payload any writer makes.
                let added = map.insert_loaded(&*field, val_bytes).ok()?;
                if !collisions.allows(field_bytes, &field, added) {
                    return None;
                }
                pos = next2;
            }
            Some(KiviDBValue::Hash(crate::hash_fields::shared(map)))
        }
        TAG_SET => {
            if payload.len() < 4 {
                return None;
            }
            let count = u32::from_le_bytes(payload[..4].try_into().ok()?) as usize;
            let mut pos = 4usize;
            let mut set = crate::member_set::MemberSet::with_capacity(hint(count));
            for _ in 0..count {
                let (bytes, next) = read_bytes_slice(payload, pos)?;
                set.insert_loaded(bytes).ok()?;
                pos = next;
            }
            Some(KiviDBValue::Set(crate::member_set::shared(set)))
        }
        TAG_SORTEDSET => {
            if payload.len() < 4 {
                return None;
            }
            let count = u32::from_le_bytes(payload[..4].try_into().ok()?) as usize;
            let mut pos = 4usize;
            let mut ss = crate::types::SortedSetInner::loader(count);
            for _ in 0..count {
                let (member_bytes, next) = read_bytes_slice(payload, pos)?;
                if next + 8 > payload.len() {
                    return None;
                }
                let score = zset_score(f64::from_bits(u64::from_le_bytes(
                    payload[next..next + 8].try_into().ok()?,
                )))?;
                ss.push_loaded(member_bytes, score).ok()?;
                pos = next + 8;
            }
            Some(KiviDBValue::SortedSet(crate::sorted_set::shared(
                ss.finish(),
            )))
        }
        TAG_JSON => {
            let (bytes, _) = read_bytes_slice(payload, 0)?;
            let s = std::str::from_utf8(bytes).ok()?;
            let v: crate::json_tree::Value = serde_json::from_str(s).ok()?;
            if crate::commands::json::value_depth(&v) >= crate::commands::json::MAX_DEPTH {
                return None;
            }
            Some(KiviDBValue::Json(Arc::new(parking_lot::RwLock::new(v))))
        }
        TAG_STREAM | TAG_STREAM_V2 | TAG_STREAM_V3 => {
            let mut cur = std::io::Cursor::new(payload);
            read_stream_value(&mut cur, tag).ok()
        }
        TAG_HASH_EX => {
            if payload.len() < 4 {
                return None;
            }
            let count = u32::from_le_bytes(payload[..4].try_into().ok()?) as usize;
            let mut pos = 4usize;
            // The payload's word for the count: a hint, no more (`hint`).
            let mut map = crate::types::HashFields::with_capacity(hint(count));
            let mut collisions = crate::hash_fields::Collisions::default();
            for _ in 0..count {
                let (field_bytes, next) = read_bytes_slice(payload, pos)?;
                let field = crate::hash_fields::loaded_name(field_bytes)?;
                let (val_bytes, next2) = read_bytes_slice(payload, next)?;
                // Two spellings of one field: not a payload any writer makes.
                let added = map.insert_loaded(&*field, val_bytes).ok()?;
                if !collisions.allows(field_bytes, &field, added) {
                    return None;
                }
                pos = next2;
            }
            // Expiries
            if pos + 4 > payload.len() {
                return None;
            }
            let exp_count = u32::from_le_bytes(payload[pos..pos + 4].try_into().ok()?) as usize;
            pos += 4;
            let mut exps = crate::types::Expiries::new();
            for _ in 0..exp_count {
                let (field_bytes, next) = read_bytes_slice(payload, pos)?;
                let field = crate::hash_fields::loaded_name(field_bytes)?;
                if next + 8 > payload.len() {
                    return None;
                }
                let abs_ms = u64::from_le_bytes(payload[next..next + 8].try_into().ok()?);
                pos = next + 8;
                // A field whose time is up is kept with its deadline, which
                // has passed: what is restored is the same here and on every
                // reader of the stream, whenever each restores it, and the
                // field goes by `field_expiry`, its `HDEL` after the restore.
                // Dropped here by each one's clock, a field the master kept
                // was gone on a replica that restored it a moment later. It
                // keeps its expiry either way: kept without one, it lived on
                // for good (a field `MIGRATE` read just as it ran out).
                if map.contains_key(&*field) {
                    exps.insert(&*field, abs_ms);
                }
            }
            let inner = crate::types::HashInner {
                fields: map,
                expiries: exps,
            };
            Some(KiviDBValue::HashEx(crate::hash_fields::shared_ex(inner)))
        }
        // A member whose time is up is kept with its deadline, as a hash
        // field is (see `TAG_HASH_EX` above).
        TAG_SET_EX => {
            let mut r = payload;
            let inner = read_set_ex(&mut r, true).ok()?;
            Some(KiviDBValue::SetEx(crate::member_set::shared_ex(inner)))
        }
        _ => None,
    }
}

/// Read a length-prefixed byte slice from `data` at `pos`.
/// Returns (bytes, next_pos) or None if out of bounds.
fn read_bytes_slice(data: &[u8], pos: usize) -> Option<(&[u8], usize)> {
    if pos + 4 > data.len() {
        return None;
    }
    let len = u32::from_le_bytes(data[pos..pos + 4].try_into().ok()?) as usize;
    let start = pos + 4;
    let end = start + len;
    if end > data.len() {
        return None;
    }
    Some((&data[start..end], end))
}

/// The checksum that seals KiviDB's own `DUMP` and `FUNCTION DUMP` payloads.
///
/// It is not Redis's CRC64, though it was meant to be: it runs the reflected
/// (least-significant-bit-first) loop with the Jones polynomial written the
/// other way round, so its sums never matched Redis's. It stays as it is,
/// since payloads written by earlier releases carry it. Redis's own payloads
/// are checked with [`redis_crc64`].
pub fn crc64_digest(data: &[u8]) -> u64 {
    // Polynomial: 0xad93d23594c935a9 (ECMA-182)
    const POLY: u64 = 0xad93d23594c935a9;
    let mut crc: u64 = 0;
    for &byte in data {
        let mut b = byte as u64;
        for _ in 0..8 {
            if (crc ^ b) & 1 != 0 {
                crc = (crc >> 1) ^ POLY;
            } else {
                crc >>= 1;
            }
            b >>= 1;
        }
    }
    crc
}

#[cfg(test)]
mod hnsw_graph_snapshot_tests {
    use super::{read_hnsw_graphs, write_hnsw_graph};
    use crate::vector::{DistanceMetric, HnswIndex, hnsw_insert, knn_hnsw};
    use std::io::Cursor;
    use std::sync::Arc;
    use std::sync::atomic::Ordering::Relaxed;

    #[test]
    fn kivihn1_section_round_trips_and_knn_matches_original() {
        let idx = Arc::new(HnswIndex::new(8, 64));
        let metric = DistanceMetric::L2;
        for i in 0..25u32 {
            let v = vec![i as f32, (i * 7) as f32, (i % 5) as f32];
            hnsw_insert(&idx, format!("doc:{i}"), v, &metric);
        }

        // The section body: the image loader consumes the `KIVIHN1` magic
        // itself while scanning for sections, then hands over to the reader.
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(&(1u32).to_le_bytes());
        write_hnsw_graph(&mut buf, "idx1", "vec", idx.as_ref()).unwrap();

        let mut cur = Cursor::new(buf);
        let graphs = read_hnsw_graphs(&mut cur).unwrap();
        let loaded = graphs.get("idx1").unwrap().get("vec").unwrap();
        assert_eq!(loaded.live_count.load(Relaxed), 25);

        let q = [12.0_f32, 84.0_f32, 3.0_f32];
        let before = knn_hnsw(idx.as_ref(), &q, 3, 64, &metric);
        let after = knn_hnsw(loaded.as_ref(), &q, 3, 64, &metric);
        assert_eq!(before.len(), after.len());
        for (a, b) in before.iter().zip(after.iter()) {
            assert_eq!(
                a.key, b.key,
                "KNN keys differ after HNSW snapshot round-trip"
            );
        }
    }

    /// An image that ends right after its databases — every snapshot written
    /// before HNSW graphs were persisted — loads with no graphs and no error.
    #[test]
    fn image_without_trailing_sections_yields_no_graphs() {
        let mut image: Vec<u8> = Vec::new();
        super::write_kdb_header(&mut image, 1).unwrap();
        super::write_kdb_db_end(&mut image).unwrap();
        let loaded = super::load_snapshot_from(Cursor::new(image)).unwrap();
        assert!(loaded.hnsw_graphs.is_empty());
        assert!(loaded.index_schemas.is_empty());
    }

    /// A section this build does not know ends the scan instead of failing
    /// the load, so an image from a newer build still opens.
    #[test]
    fn unknown_trailing_section_is_ignored() {
        let mut image: Vec<u8> = Vec::new();
        super::write_kdb_header(&mut image, 1).unwrap();
        super::write_kdb_db_end(&mut image).unwrap();
        image.extend_from_slice(b"KIVIZZ9\0");
        image.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9]);
        let loaded = super::load_snapshot_from(Cursor::new(image)).unwrap();
        assert_eq!(loaded.dbs.len(), 1);
    }
}

#[cfg(test)]
mod stream_idmp_persistence_tests {
    use super::*;

    fn round_trip(inner: &StreamInner) -> (u8, StreamInner) {
        let mut buf = Vec::new();
        write_stream_value(&mut buf, inner).unwrap();
        let tag = buf[0];
        let mut cur = std::io::Cursor::new(&buf[1..]);
        match read_stream_value(&mut cur, tag).unwrap() {
            KiviDBValue::Stream(s) => (tag, s.read().clone()),
            _ => panic!("expected a stream"),
        }
    }

    #[test]
    fn a_stream_that_never_used_idempotency_keeps_the_older_encoding() {
        let (tag, back) = round_trip(&StreamInner::new());
        assert_eq!(tag, TAG_STREAM_V2);
        assert!(back.idmp.is_unused());
    }

    #[test]
    fn idempotency_state_survives_a_dump_and_load() {
        let mut inner = StreamInner::new();
        inner.idmp.duration_secs = Some(300);
        inner.idmp.iids_added = 2;
        inner.idmp.iids_duplicates = 1;
        let mut state = crate::types::ProducerIdmp::default();
        for (iid, ms) in [("a", 1u64), ("b", 2)] {
            let iid: Arc<[u8]> = Arc::from(iid.as_bytes());
            state.by_iid.insert(Arc::clone(&iid), StreamId::new(ms, 0));
            state.order.push_back(crate::types::IdmpRecord {
                iid,
                entry_id: StreamId::new(ms, 0),
                added_ms: 1000 + ms,
            });
        }
        inner.idmp.producers.insert(Arc::from(&b"p1"[..]), state);

        let (tag, back) = round_trip(&inner);
        assert_eq!(tag, TAG_STREAM_V3);
        assert_eq!(back.idmp.duration_secs, Some(300));
        assert_eq!(back.idmp.maxsize, None);
        assert_eq!((back.idmp.iids_added, back.idmp.iids_duplicates), (2, 1));
        let p = &back.idmp.producers[&b"p1"[..]];
        assert_eq!(p.order.len(), 2);
        assert_eq!(p.order[0].added_ms, 1001);
        assert_eq!(p.by_iid[&b"b"[..]], StreamId::new(2, 0));
    }
}

#[cfg(test)]
mod dump_payload_tests {
    use super::*;

    /// Every list loader refuses an element longer than a list holds
    /// (`list_values::MAX_ELEMENT`, lowered here to 100 bytes) with an
    /// error, and loads one at the limit.
    #[test]
    fn list_loaders_refuse_an_element_over_the_limit() {
        crate::list_values::set_test_max_element(Some(100));
        // An RDB string of `len` bytes (`len` below 16,384).
        let rdb_string = |len: usize| {
            let mut out = vec![0x40 | (len >> 8) as u8, len as u8];
            out.resize(2 + len, b'e');
            out
        };
        for len in [100, 101, 2_000] {
            let fits = len <= 100;
            // RDB_TYPE_LIST: a count, then each element.
            let mut list = vec![2];
            list.extend(rdb_string(10));
            list.extend(rdb_string(len));
            // RDB_TYPE_LIST_QUICKLIST_2: a count of nodes, each a container
            // (1, a plain element) and its bytes.
            let mut quicklist = vec![2, 1];
            quicklist.extend(rdb_string(10));
            quicklist.push(1);
            quicklist.extend(rdb_string(len));
            for (type_id, payload) in [(1u8, &list), (18, &quicklist)] {
                let read = rdb_read_value(&mut &payload[..], type_id);
                match read {
                    Ok(Some(KiviDBValue::List(l))) if fits => {
                        assert_eq!(l.read().len(), 2, "{type_id} {len}");
                    }
                    Err(e) if !fits => {
                        assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{type_id} {len}");
                        assert!(e.to_string().contains("list element"), "{e}");
                    }
                    other => panic!("{type_id} {len}: {:?}", other.map(|v| v.is_some())),
                }
            }
            // The native encoding (snapshots, `DUMP`).
            let mut native = Vec::new();
            crate::list_values::set_test_max_element(None);
            let value: ListValues = [&b"a"[..], &vec![b'e'; len]].into_iter().collect();
            serialize_value(
                &KiviDBValue::List(Arc::new(parking_lot::RwLock::new(value))),
                &mut native,
            )
            .unwrap();
            crate::list_values::set_test_max_element(Some(100));
            assert_eq!(deserialize_value(&native).is_some(), fits, "{len}");
        }
        crate::list_values::set_test_max_element(None);
    }

    /// A set whose members have deadlines is written under its own tag,
    /// which a build without set member deadlines refuses ("unknown type
    /// tag 18"), and comes back with each deadline, in a snapshot entry and
    /// in a `DUMP` payload. Once no member has one it is written as a plain
    /// set, which every build reads. A member past its time is dropped on
    /// load, and kept where the stream removes it (`RESTORE`).
    #[test]
    fn a_set_with_member_deadlines_has_its_own_tag_and_comes_back_whole() {
        let far = 4_102_444_800_000;
        let mut inner = crate::types::SetInner::default();
        for member in [&b"a"[..], b"b", b"c", b"old"] {
            inner.members.insert_bytes(member);
        }
        inner.expiries.insert(b"b", far);
        inner.expiries.insert(b"old", 1);
        let value = KiviDBValue::SetEx(crate::member_set::shared_ex(inner.clone()));
        let mut entry = Vec::new();
        serialize_value(&value, &mut entry).unwrap();
        assert_eq!(entry[0], TAG_SET_EX);
        let deadlines = |value: Option<KiviDBValue>| match value {
            Some(KiviDBValue::SetEx(set)) => {
                let set = set.read();
                let mut out: Vec<(Vec<u8>, Option<u64>)> = set
                    .members
                    .iter()
                    .map(|m| {
                        let m = m.to_vec();
                        let at = set.deadline(&m);
                        (m, at)
                    })
                    .collect();
                out.sort();
                out
            }
            other => panic!(
                "not a set with deadlines: {:?}",
                other.map(|v| v.type_name())
            ),
        };
        let kept = vec![
            (b"a".to_vec(), None),
            (b"b".to_vec(), Some(far)),
            (b"c".to_vec(), None),
            (b"old".to_vec(), Some(1)),
        ];
        assert_eq!(deadlines(deserialize_value(&entry)), kept);
        assert_eq!(
            deadlines(restore_payload(&dump_payload(&value).unwrap())),
            kept
        );
        // A snapshot entry read at startup: the member past its time is
        // left out.
        let loaded = read_set_ex(&mut &entry[1..], false).unwrap();
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded.deadline(b"b"), Some(far));
        assert!(!loaded.members.contains(b"old"));
        // A deadline for a member the set does not have is refused.
        let mut stray = entry.clone();
        let at = stray.windows(3).rposition(|w| w == b"old").unwrap();
        stray[at..at + 3].copy_from_slice(b"new");
        assert!(deserialize_value(&stray).is_none());
        // No deadlines left: a plain set.
        inner.expiries.clear();
        let mut plain = Vec::new();
        serialize_value(
            &KiviDBValue::SetEx(crate::member_set::shared_ex(inner)),
            &mut plain,
        )
        .unwrap();
        assert_eq!(plain[0], TAG_SET);
        assert!(matches!(
            deserialize_value(&plain),
            Some(KiviDBValue::Set(set)) if set.read().len() == 4
        ));
    }

    #[test]
    fn every_type_round_trips_including_the_ones_dump_used_to_refuse() {
        let string = KiviDBValue::String(SharedBytes::from(&b"hello"[..]));
        let mut ts = TsInner::new();
        ts.samples.insert(1000, 21.5);
        ts.labels.insert("room".into(), "kitchen".into());
        let series = KiviDBValue::TimeSeries(Arc::new(parking_lot::RwLock::new(ts)));
        let mut vs = VectorSetInner::new(2);
        vs.entries.insert(
            "a".into(),
            VSetEntry {
                vector: Some(vec![1.0, 2.0].into()),
                attrs: None,
            },
        );
        let vset = KiviDBValue::VectorSet(Arc::new(parking_lot::RwLock::new(vs)));

        for value in [string, series, vset] {
            let payload = dump_payload(&value).unwrap();
            let back = restore_payload(&payload).expect("payload restores");
            assert_eq!(back.type_name(), value.type_name());
        }

        let payload = dump_payload(&KiviDBValue::TimeSeries(Arc::new(
            parking_lot::RwLock::new({
                let mut ts = TsInner::new();
                ts.samples.insert(7, 1.5);
                ts.labels.insert("k".into(), "v".into());
                ts
            }),
        )))
        .unwrap();
        match restore_payload(&payload).unwrap() {
            KiviDBValue::TimeSeries(arc) => {
                let ts = arc.read();
                assert_eq!(ts.samples.get(&7), Some(&1.5));
                assert_eq!(ts.labels.get("k").map(String::as_str), Some("v"));
            }
            _ => panic!("expected a time series"),
        }
    }

    /// A set of `quant` with a few elements, one with attributes.
    fn vset(quant: crate::vector::quant::Quant, chosen: bool) -> VectorSetInner {
        use crate::vector::quant::StoredVector;
        let dim = 70;
        let mut vs = VectorSetInner::with_metric(dim, crate::vector::DistanceMetric::L2);
        vs.quant = quant;
        vs.quant_chosen = chosen;
        for n in 0..5u8 {
            let v: Vec<f32> = (0..dim)
                .map(|i| ((i * 7 + n as usize * 13) % 11) as f32 - 5.0)
                .collect();
            vs.entries.insert(
                crate::key_bytes::KeyBytes::from(&[b'e', n, 0xff][..]),
                VSetEntry {
                    vector: Some(StoredVector::quantize(quant, v).unwrap()),
                    attrs: (n == 3).then(|| r#"{"n":3}"#.into()),
                },
            );
        }
        vs
    }

    /// `b` is `a` restored: the same but for an f32 set's choice, which is
    /// not kept, as through a reload.
    fn assert_same_vset(a: &VectorSetInner, b: &VectorSetInner) {
        use crate::vector::quant::Quant;
        assert_eq!(a.dim, b.dim);
        assert_eq!(a.metric, b.metric);
        assert_eq!(a.quant, b.quant);
        assert_eq!(b.quant_chosen, a.quant != Quant::F32);
        assert_eq!(a.entries.len(), b.entries.len());
        for (name, entry) in &a.entries {
            let other = &b.entries[name];
            assert_eq!(entry.vector, other.vector, "{name:?}");
            assert_eq!(entry.attrs, other.attrs, "{name:?}");
        }
    }

    /// Every quantization through `DUMP` and `RESTORE`: each element's
    /// stored vector bit for bit (#722).
    #[test]
    fn a_dump_keeps_every_vector_set_whole() {
        use crate::vector::quant::Quant;
        for (quant, chosen) in [
            (Quant::F32, false),
            (Quant::F32, true),
            (Quant::Q8, true),
            (Quant::Bin, true),
        ] {
            let want = vset(quant, chosen);
            let payload = dump_payload(&KiviDBValue::VectorSet(Arc::new(
                parking_lot::RwLock::new(want.clone()),
            )))
            .unwrap();
            match restore_payload_checked(&payload) {
                Ok(KiviDBValue::VectorSet(arc)) => assert_same_vset(&want, &arc.read()),
                other => panic!("{quant:?}: {:?}", other.map(|v| v.type_name())),
            }
        }
    }

    /// A `DUMP` writes a set as a snapshot does: an f32 one, `NOQUANT`
    /// too, as 1.2 wrote it, so a 1.2 node restores it.
    #[test]
    fn a_dump_writes_f32_sets_as_1_2_did() {
        use crate::vector::quant::Quant;
        let tag_of = |vs: VectorSetInner| {
            let value = KiviDBValue::VectorSet(Arc::new(parking_lot::RwLock::new(vs)));
            let image = image(&value);
            let dumped = dump_payload(&value).unwrap();
            let at = |bytes: &[u8]| {
                bytes
                    .windows(5)
                    .position(|w| w[1..] == 70u32.to_le_bytes())
                    .map(|i| bytes[i])
            };
            (at(&image), at(&dumped))
        };
        let (legacy, v2) = (Some(TAG_VECTORSET), Some(TAG_VECTORSET_V2));
        assert_eq!(tag_of(vset(Quant::F32, false)), (legacy, legacy));
        assert_eq!(tag_of(vset(Quant::F32, true)), (legacy, legacy));
        assert_eq!(tag_of(vset(Quant::Bin, true)), (v2, v2));
        assert_eq!(tag_of(vset(Quant::Q8, true)), (v2, v2));
    }

    /// A series' samples and settings through `DUMP` and `RESTORE`, field by
    /// field; its links to other series are left out (#593).
    #[test]
    fn a_dump_keeps_a_series_whole_but_its_links() {
        let mut want = TsInner::new();
        for (at, value) in [(1000, 21.5), (2000, -3.25), (3000, f64::MAX)] {
            want.samples.insert(at, value);
        }
        want.last_ts = Some(3000);
        want.retention = 86_400_000;
        want.chunk_size = 256;
        want.duplicate_policy = crate::types::DuplicatePolicy::Min;
        want.labels.insert("room".into(), "kitchen".into());
        want.labels.insert("floor".into(), "2".into());
        let mut linked = want.clone();
        linked.rules.push(crate::types::CompactionRule {
            dest_key: "d".into(),
            aggregation: crate::types::TsAggregation::Avg,
            bucket_duration: 60_000,
            align_timestamp: 5,
        });
        linked.source = Some("s".into());
        let payload = dump_payload(&KiviDBValue::TimeSeries(Arc::new(
            parking_lot::RwLock::new(linked),
        )))
        .unwrap();
        let Ok(KiviDBValue::TimeSeries(arc)) = restore_payload_checked(&payload) else {
            panic!("expected a time series");
        };
        let got = arc.read();
        assert_eq!(got.samples, want.samples);
        assert_eq!(got.last_ts, want.last_ts);
        assert_eq!(got.retention, want.retention);
        assert_eq!(got.chunk_size, want.chunk_size);
        assert_eq!(got.duplicate_policy, want.duplicate_policy);
        assert_eq!(got.labels, want.labels);
        assert!(got.rules.is_empty());
        assert_eq!(got.source, None);
    }

    /// `payload`'s value with `edit` applied, sealed again.
    fn resealed(payload: &[u8], edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut data = payload[..payload.len() - 10].to_vec();
        edit(&mut data);
        let crc = crc64_digest(&data);
        data.extend_from_slice(&DUMP_VERSION);
        data.extend_from_slice(&crc.to_le_bytes());
        data
    }

    /// A payload this version cannot read — a type or quantization from a
    /// newer one, or one cut short — is refused as bad data, never read in
    /// part; one whose checksum fails, as such.
    #[test]
    fn a_payload_from_a_newer_version_or_cut_short_is_refused() {
        use crate::vector::quant::Quant;
        let value =
            KiviDBValue::VectorSet(Arc::new(parking_lot::RwLock::new(vset(Quant::Q8, true))));
        let payload = dump_payload(&value).unwrap();
        // The set's tag, then its dimension, metric and quantization.
        let tag = payload
            .windows(7)
            .position(|w| w[0] == TAG_VECTORSET_V2 && w[1..5] == 70u32.to_le_bytes())
            .unwrap();
        let unknown_type = resealed(&payload, |d| d[tag] = 0xee);
        let unknown_quant = resealed(&payload, |d| d[tag + 6] = 0xee);
        let cut = resealed(&payload, |d| d.truncate(d.len() - 20));
        let extended = resealed(&payload, |d| d.push(0));
        for (what, bad) in [
            ("type", unknown_type),
            ("quantization", unknown_quant),
            ("cut", cut),
            ("extended", extended),
        ] {
            assert_eq!(
                restore_payload_checked(&bad).err(),
                Some(RestoreError::BadData),
                "{what}"
            );
        }
        let mut flipped = payload.clone();
        flipped[tag + 10] ^= 1;
        assert_eq!(
            restore_payload_checked(&flipped).err(),
            Some(RestoreError::VersionOrChecksum)
        );
        let short = &payload[..payload.len() - 1];
        assert_eq!(
            restore_payload_checked(short).err(),
            Some(RestoreError::VersionOrChecksum)
        );
    }

    /// A series' payload cut anywhere is refused.
    #[test]
    fn a_series_payload_cut_anywhere_is_refused() {
        let payload = dump_payload(&linked_series()).unwrap();
        let data_len = payload.len() - 10;
        for keep in 0..data_len {
            let bad = resealed(&payload, |d| d.truncate(keep));
            assert!(restore_payload_checked(&bad).is_err(), "cut at {keep}");
        }
    }

    /// A series with a rule to `lp:d` and the source `lp:s`: links.
    fn linked_series() -> KiviDBValue {
        let mut ts = TsInner::new();
        ts.samples.insert(1, 2.5);
        ts.last_ts = Some(1);
        ts.labels.insert("k".into(), "v".into());
        ts.rules.push(crate::types::CompactionRule {
            dest_key: "lp:d".into(),
            aggregation: crate::types::TsAggregation::Sum,
            bucket_duration: 10,
            align_timestamp: 0,
        });
        ts.source = Some("lp:s".into());
        KiviDBValue::TimeSeries(Arc::new(parking_lot::RwLock::new(ts)))
    }

    /// The series' KDB image as a snapshot writes it.
    fn image(value: &KiviDBValue) -> Vec<u8> {
        let mut out = Vec::new();
        write_kdb_header(&mut out, 1).unwrap();
        write_kdb_entry(&mut out, DUMP_IMAGE_KEY, value.view()).unwrap();
        write_kdb_db_end(&mut out).unwrap();
        out
    }

    /// `DUMP` leaves a series' links out (#593); a snapshot written after
    /// it on the same thread keeps them.
    #[test]
    fn a_dump_leaves_links_out_and_a_snapshot_after_it_keeps_them() {
        let series = linked_series();
        let payload = dump_payload(&series).unwrap();
        match restore_payload(&payload).unwrap() {
            KiviDBValue::TimeSeries(arc) => {
                let ts = arc.read();
                assert!(ts.rules.is_empty() && ts.source.is_none());
                assert_eq!(ts.samples.get(&1), Some(&2.5));
                assert_eq!(ts.labels.get("k").map(String::as_str), Some("v"));
            }
            _ => panic!("expected a time series"),
        }
        let loaded = load_snapshot_from(&image(&series)[..]).unwrap();
        match loaded.dbs[0].values().next().unwrap() {
            KiviDBValue::TimeSeries(arc) => {
                let ts = arc.read();
                assert_eq!(ts.rules.len(), 1);
                assert_eq!(ts.source.as_deref(), Some("lp:s"));
            }
            _ => panic!("expected a time series"),
        }
    }

    #[test]
    fn dump_restore_round_trip_preserves_ignore_settings() {
        let mut ts = TsInner::new();
        ts.samples.insert(100, 1.5);
        ts.last_ts = Some(100);
        ts.ignore_max_time_diff = 500;
        ts.ignore_max_val_diff = 0.25;
        let series = KiviDBValue::TimeSeries(Arc::new(parking_lot::RwLock::new(ts)));
        let payload = dump_payload(&series).unwrap();
        match restore_payload(&payload).unwrap() {
            KiviDBValue::TimeSeries(arc) => {
                let got = arc.read();
                assert_eq!(got.ignore_max_time_diff, 500);
                assert_eq!(got.ignore_max_val_diff, 0.25);
                assert_eq!(got.samples.get(&100), Some(&1.5));
            }
            _ => panic!("expected a time series"),
        }
        let loaded = load_snapshot_from(&image(&series)[..]).unwrap();
        match loaded.dbs[0].values().next().unwrap() {
            KiviDBValue::TimeSeries(arc) => {
                let got = arc.read();
                assert_eq!(got.ignore_max_time_diff, 500);
                assert_eq!(got.ignore_max_val_diff, 0.25);
            }
            _ => panic!("expected a time series"),
        }
    }

    /// A series with links and `IGNORE` settings keeps all of them through
    /// a snapshot, its source the empty key too; one with neither a source
    /// nor rules keeps its settings. A value difference `IGNORE` refuses
    /// (NaN, below 0) is refused in an image as well.
    #[test]
    fn a_snapshot_keeps_ignore_settings_beside_the_links() {
        for source in [Some("lp:s"), Some(""), None] {
            let series = linked_series();
            if let KiviDBValue::TimeSeries(arc) = &series {
                let mut ts = arc.write();
                ts.source = source.map(str::to_string);
                ts.ignore_max_time_diff = 7;
                ts.ignore_max_val_diff = 0.5;
            }
            let bytes = image(&series);
            let loaded = load_snapshot_from(&bytes[..]).unwrap();
            let Some(KiviDBValue::TimeSeries(arc)) = loaded.dbs[0].values().next() else {
                panic!("expected a time series");
            };
            let got = arc.read();
            assert_eq!(got.source.as_deref(), source);
            assert_eq!(got.rules.len(), 1);
            assert_eq!(got.ignore_max_time_diff, 7);
            assert_eq!(got.ignore_max_val_diff, 0.5);
            assert_eq!(got.samples.get(&1), Some(&2.5));
        }
        for bad in [f64::NAN, -1.0] {
            let mut ts = TsInner::new();
            ts.samples.insert(1, 1.0);
            ts.ignore_max_time_diff = 1;
            ts.ignore_max_val_diff = bad;
            let series = KiviDBValue::TimeSeries(Arc::new(parking_lot::RwLock::new(ts)));
            assert!(load_snapshot_from(&image(&series)[..]).is_err(), "{bad}");
        }
    }

    /// A series with `rules` (destination, aggregation) and `source`.
    fn series_with(rules: &[&str], source: Option<&str>) -> KiviDBValue {
        let mut ts = TsInner::new();
        ts.samples.insert(1000, 1.5);
        ts.last_ts = Some(1000);
        for dest in rules {
            ts.rules.push(crate::types::CompactionRule {
                dest_key: (*dest).into(),
                aggregation: crate::types::TsAggregation::Avg,
                bucket_duration: 60_000,
                align_timestamp: 0,
            });
        }
        ts.source = source.map(str::to_string);
        KiviDBValue::TimeSeries(Arc::new(parking_lot::RwLock::new(ts)))
    }

    /// The source of series `key` in `loaded`'s first database.
    fn source_of(loaded: &LoadedSnapshot, key: &str) -> Option<String> {
        match loaded.dbs[0].get(key.as_bytes()) {
            Some(KiviDBValue::TimeSeries(arc)) => arc.read().source.clone(),
            other => panic!("{key}: not a series: {:?}", other.is_some()),
        }
    }

    /// One database of `entries`, as entries are written, with no section.
    fn image_of(entries: &[(&str, KiviDBValue)]) -> Vec<u8> {
        let mut out = Vec::new();
        write_kdb_header(&mut out, 1).unwrap();
        for (key, value) in entries {
            write_kdb_entry(&mut out, *key, value.view()).unwrap();
        }
        write_kdb_db_end(&mut out).unwrap();
        out
    }

    /// What loading `bytes` says of its links, and what it loads.
    fn links_of(bytes: &[u8]) -> (LoadedSnapshot, TsLinks) {
        let loaded = load_snapshot_from(bytes).unwrap();
        let links = loaded.ts_links;
        (loaded, links)
    }

    /// An image as 1.1 wrote it, rules on their sources and no series naming
    /// its source, is undecided: a master links it, with its stream. The
    /// reader itself links nothing.
    #[test]
    fn an_image_of_1_1_is_undecided() {
        let bytes = image_of(&[
            ("src", series_with(&["dst", "str", "none", "src"], None)),
            ("dst", series_with(&["dst2"], None)),
            ("dst2", series_with(&[], None)),
            ("str", KiviDBValue::String(SharedBytes::from(&b"v"[..]))),
        ]);
        let (loaded, links) = links_of(&bytes);
        assert_eq!(links, TsLinks::Undecided);
        assert_eq!(source_of(&loaded, "dst"), None);
        assert_eq!(source_of(&loaded, "dst2"), None);
        match loaded.dbs[0].get(&b"src"[..]) {
            Some(KiviDBValue::TimeSeries(arc)) => assert_eq!(arc.read().rules.len(), 4),
            _ => panic!("expected a time series"),
        }
        // Nothing to decide without a rule.
        let (_, links) = links_of(&image_of(&[("dst2", series_with(&[], None))]));
        assert_eq!(links, TsLinks::AsWritten);
    }

    /// An image in which a series names its source has its links as
    /// written: a rule whose destination names no source stays dead (#593).
    #[test]
    fn an_image_with_a_source_keeps_its_links_as_written() {
        let bytes = image_of(&[
            ("src", series_with(&["live", "dead"], None)),
            ("live", series_with(&[], Some("src"))),
            ("dead", series_with(&[], None)),
        ]);
        let (loaded, links) = links_of(&bytes);
        assert_eq!(links, TsLinks::AsWritten);
        assert_eq!(source_of(&loaded, "live").as_deref(), Some("src"));
        assert_eq!(source_of(&loaded, "dead"), None);
    }

    /// Whether a series names its source is decided as the series are read,
    /// before keys past their time go: an image whose one destination naming
    /// its source has expired is as written, loaded where expired keys are
    /// dropped (a master's `RESTORE`, a tool) or kept (a load under the AOF,
    /// a replica).
    #[test]
    fn a_destination_past_its_time_still_counts_as_named() {
        let mut bytes = image_of(&[
            ("src", series_with(&["dst"], None)),
            ("dst", series_with(&[], Some("src"))),
        ]);
        let expiries: HashMap<Key, u64> = [(Key::from(&b"dst"[..]), 1u64)].into_iter().collect();
        write_kdb_expiry_maps(&mut bytes, &[expiries]).unwrap();
        let (loaded, links) = links_of(&bytes);
        assert_eq!(links, TsLinks::AsWritten);
        assert!(!loaded.dbs[0].contains_key(&b"dst"[..]));
        let held = crate::expiry::hold();
        let (loaded, links) = links_of(&bytes);
        drop(held);
        assert_eq!(links, TsLinks::AsWritten);
        assert_eq!(source_of(&loaded, "dst").as_deref(), Some("src"));
    }

    /// `entries`, one database, as `write_kdb_image` writes them and as a
    /// capture of the keyspace (`SAVE`, a full sync) writes them.
    fn written_both_ways(entries: Vec<(&str, KiviDBValue)>) -> (Vec<u8>, Vec<u8>) {
        let map: HashMap<Key, KiviDBValue> = entries
            .into_iter()
            .map(|(k, v)| (Key::from(k.as_bytes()), v))
            .collect();
        let mut out = Vec::new();
        write_kdb_image(&mut out, std::slice::from_ref(&map), None).unwrap();
        let store = crate::store::new_store(1);
        restore_into_store(vec![map], &store);
        let captured = freeze_dataset(&store, None)
            .unwrap()
            .into_payload()
            .unwrap();
        (out, captured)
    }

    /// An image with rules and no series naming its source, all of its rules
    /// dead, is written with the links section, and reads back as written;
    /// one with a live link, or with no rules, is written without it, byte
    /// for byte the image this release wrote before the section. So by
    /// `write_kdb_image` and by a capture of the keyspace alike.
    #[test]
    fn an_image_of_dead_rules_alone_reads_back_as_written() {
        let (dead, captured) = written_both_ways(vec![("src", series_with(&["dst"], None))]);
        assert!(dead.ends_with(KDB_TS_LINKS_MAGIC));
        assert_eq!(captured, dead);
        assert_eq!(links_of(&dead).1, TsLinks::AsWritten);

        for value in [series_with(&[], Some("src")), series_with(&[], None)] {
            let (image, captured) = written_both_ways(vec![("dst", value.clone())]);
            let mut want = image_of(&[("dst", value)]);
            write_kdb_functions_section(&mut want, function_libraries().as_deref()).unwrap();
            assert_eq!(image, want);
            assert_eq!(captured, want);
        }
    }

    /// An image begun while the node holds rules it has not linked ends with
    /// the undecided section, by either writer, and reads back undecided:
    /// with a series that names its source too (a rule made at runtime),
    /// and with all its rules dead. Without rules it is written as before.
    #[test]
    fn an_image_begun_with_links_undecided_says_so() {
        UNDECIDED_HERE.set(true);
        let images = [
            vec![("src", series_with(&["dst"], None))],
            vec![
                ("src", series_with(&["dst", "new"], None)),
                ("new", series_with(&[], Some("src"))),
            ],
        ]
        .map(written_both_ways);
        let (plain, plain_captured) = written_both_ways(vec![("dst", series_with(&[], None))]);
        UNDECIDED_HERE.set(false);
        for (image, captured) in images {
            assert!(image.ends_with(KDB_TS_UNDECIDED_MAGIC));
            assert!(captured.ends_with(KDB_TS_UNDECIDED_MAGIC));
            assert_eq!(links_of(&image).1, TsLinks::Undecided);
            assert_eq!(links_of(&captured).1, TsLinks::Undecided);
        }
        let mut want = image_of(&[("dst", series_with(&[], None))]);
        write_kdb_functions_section(&mut want, function_libraries().as_deref()).unwrap();
        assert_eq!(plain, want);
        assert_eq!(plain_captured, want);
    }

    /// A payload as 1.2.0's `DUMP` wrote a series with links: the image,
    /// the version, the checksum. tests/ts.rs restores it.
    #[test]
    fn a_payload_with_links_as_1_2_0_wrote_it() {
        let mut payload = image(&linked_series());
        let crc = crc64_digest(&payload);
        payload.extend_from_slice(&DUMP_VERSION);
        payload.extend_from_slice(&crc.to_le_bytes());
        let hex: String = payload.iter().map(|b| format!("{b:02x}")).collect();
        println!("LINKED_PAYLOAD={hex}");
        match restore_payload(&payload).unwrap() {
            KiviDBValue::TimeSeries(arc) => {
                assert_eq!(arc.read().rules.len(), 1);
                assert_eq!(arc.read().source.as_deref(), Some("lp:s"));
            }
            _ => panic!("expected a time series"),
        }
    }

    #[test]
    fn a_corrupted_payload_is_rejected() {
        let mut payload =
            dump_payload(&KiviDBValue::String(SharedBytes::from(&b"hello"[..]))).unwrap();
        assert!(restore_payload(&payload).is_some());
        payload[1] ^= 0xff;
        assert!(
            restore_payload(&payload).is_none(),
            "checksum must catch a flipped byte"
        );
        assert!(restore_payload(b"short").is_none());
        assert!(restore_payload(&[]).is_none());
    }
}

/// A hash field's deadline is the same millisecond after every way a hash
/// is written and read back: a KDB image (a save, a full sync, the AOF's
/// preamble), a `DUMP` payload (`RESTORE`, `MIGRATE`) and a Redis RDB file.
/// Deadlines are kept as the Unix milliseconds they are written as, so no
/// clock is read on the way and each round trip is exact, every time. They
/// were kept as `Instant`s and converted by reading both clocks, and a field
/// now and then read back 1 ms off (#448, #594).
#[cfg(test)]
mod field_deadline_tests {
    use super::*;

    /// Deadlines of every kind: ahead, at every point of a few seconds,
    /// passed, the latest Redis allows, and far past it (a file from
    /// elsewhere may hold one).
    fn deadlines() -> Vec<u64> {
        let base = unix_ms_now() + 3_600_000;
        let mut out: Vec<u64> = (0..1_000).map(|i| base + i * 7 + i % 3).collect();
        out.extend([
            unix_ms_now() - 5_000,
            1,
            crate::commands::helpers::MAX_FIELD_DEADLINE_MS as u64,
            u64::MAX >> 1,
            u64::MAX,
        ]);
        out
    }

    fn hash_with(deadlines: &[u64]) -> KiviDBValue {
        let mut inner = crate::types::HashInner::new();
        for (i, at) in deadlines.iter().enumerate() {
            let field = format!("f{i}");
            inner.fields.insert_bytes(&field, b"v");
            inner.expiries.insert(field, *at);
        }
        KiviDBValue::HashEx(Arc::new(parking_lot::RwLock::new(inner)))
    }

    /// The deadlines of `value`'s fields, as `HPEXPIRETIME` gives them.
    fn read_back(value: &KiviDBValue, n: usize) -> Vec<u64> {
        let KiviDBValue::HashEx(hash) = value else {
            panic!("not a hash with field TTLs");
        };
        let hash = hash.read();
        (0..n)
            .map(|i| hash.expiries[format!("f{i}").as_str()])
            .collect()
    }

    /// The bounds `field_deadline_ms` puts on a deadline a command gives.
    #[test]
    fn a_command_deadline_is_bounded_as_redis_bounds_it() {
        let max = crate::commands::helpers::MAX_FIELD_DEADLINE_MS;
        use crate::commands::helpers::field_deadline_ms;
        assert_eq!(field_deadline_ms(max, false, 0), Some(max));
        assert_eq!(field_deadline_ms(max + 1, false, 0), None);
        assert_eq!(
            field_deadline_ms(max / 1000, true, 0),
            Some(max / 1000 * 1000)
        );
        assert_eq!(field_deadline_ms(max / 1000 + 1, true, 0), None);
        assert_eq!(field_deadline_ms(i64::MAX, true, 0), None);
        assert_eq!(field_deadline_ms(1000, false, max - 1000), Some(max));
        assert_eq!(field_deadline_ms(1001, false, max - 1000), None);
    }

    /// Through a `DUMP` payload every deadline is kept, a passed one too:
    /// `RESTORE` keeps it for `field_expiry` to remove.
    #[test]
    fn a_dump_payload_keeps_each_deadline_exactly() {
        let want = deadlines();
        let payload = dump_payload(&hash_with(&want)).unwrap();
        let back = restore_payload(&payload).expect("payload restores");
        assert_eq!(read_back(&back, want.len()), want);
        // Again from what came back: a second hop (`MIGRATE` on).
        let again = restore_payload(&dump_payload(&back).unwrap()).unwrap();
        assert_eq!(read_back(&again, want.len()), want);
    }

    /// Through a KDB image every deadline still to come is kept; a load
    /// with fields held (an AOF's preamble, a replica's sync) keeps the
    /// passed one too.
    #[test]
    fn a_kdb_image_keeps_each_deadline_exactly() {
        let want = deadlines();
        let mut out = Vec::new();
        write_kdb_header(&mut out, 1).unwrap();
        write_kdb_entry(&mut out, "h", hash_with(&want).view()).unwrap();
        write_kdb_db_end(&mut out).unwrap();
        write_kdb_expiry_maps(&mut out, &[HashMap::<Key, u64>::new()]).unwrap();
        let _hold = crate::expiry::hold();
        let loaded = load_snapshot_from(&out[..]).unwrap();
        assert_eq!(read_back(&loaded.dbs[0][&b"h"[..]], want.len()), want);
    }

    /// A file or a payload whose hash names one field twice, in two
    /// spellings (`é`, and U+F7C3 U+F7A9, which stands for the same two
    /// bytes): refused, not loaded as one field where the count says two.
    /// (A name repeated alike is set twice, as before: see
    /// `a_payload_naming_a_field_twice_keeps_its_first_place_and_last_value`.)
    #[test]
    fn two_spellings_of_one_field_are_refused() {
        let other = "\u{F7C3}\u{F7A9}".as_bytes();
        let hash = |second: &[u8]| {
            let mut fields = crate::types::HashFields::new();
            fields.insert_bytes("\u{e9}", b"1");
            fields.insert_bytes(second, b"2");
            KiviDBValue::Hash(crate::hash_fields::shared(fields))
        };
        // Written with a stand-in of the same length, put back by hand.
        let swap = |mut bytes: Vec<u8>| {
            let at = bytes
                .windows(6)
                .position(|w| w == b"zzzzzz")
                .expect("the stand-in");
            bytes[at..at + 6].copy_from_slice(other);
            bytes
        };
        let mut payload = Vec::new();
        serialize_value(&hash(b"zzzzzz"), &mut payload).unwrap();
        assert!(deserialize_value(&payload).is_some());
        assert!(deserialize_value(&swap(payload)).is_none());
        // Such a spelling alone (1.2.0 kept a name given to `HIMPORT` so) is
        // read as before.
        let mut alone = crate::types::HashFields::new();
        alone.insert_bytes("zzzzzz", b"2");
        let mut payload = Vec::new();
        serialize_value(
            &KiviDBValue::Hash(crate::hash_fields::shared(alone)),
            &mut payload,
        )
        .unwrap();
        let Some(KiviDBValue::Hash(read)) = deserialize_value(&swap(payload)) else {
            panic!("refused");
        };
        assert_eq!(read.read().get_bytes("\u{e9}"), Some(&b"2"[..]));

        let mut image = Vec::new();
        write_kdb_header(&mut image, 1).unwrap();
        write_kdb_entry(&mut image, "h", hash(b"zzzzzz").view()).unwrap();
        write_kdb_db_end(&mut image).unwrap();
        write_kdb_expiry_maps(&mut image, &[HashMap::<Key, u64>::new()]).unwrap();
        assert!(load_snapshot_from(&image[..]).is_ok());
        let err = load_snapshot_from(&swap(image)[..]).err().expect("refused");
        assert!(err.to_string().contains("duplicate hash field"), "{err}");

        // With field TTLs too.
        let mut inner = crate::types::HashInner::new();
        inner.fields.insert_bytes("\u{e9}", b"1");
        inner.fields.insert_bytes("zzzzzz", b"2");
        inner.expiries.insert("zzzzzz", 4_102_444_800_000);
        let ex = KiviDBValue::HashEx(Arc::new(parking_lot::RwLock::new(inner)));
        let mut payload = Vec::new();
        serialize_value(&ex, &mut payload).unwrap();
        assert!(deserialize_value(&payload).is_some());
        assert!(deserialize_value(&swap(payload)).is_none());
    }

    /// Bytes as 1.2.0 writes them: a KDB image and a `DUMP` payload of `h`,
    /// fields `a` `b` `c`, `a` due at 4102444800123 and `b` at
    /// 4102444800999 (`HPEXPIREAT`), `c` with none. Saved by a server of the
    /// format before deadlines were kept as Unix milliseconds; they load to
    /// the very deadlines, and are written back byte for byte (#594).
    #[test]
    fn deadlines_written_by_1_2_0_load_exactly() {
        fn unhex(s: &str) -> Vec<u8> {
            (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
                .collect()
        }
        // The whole file: its header, `h`, the end of the database and an
        // empty key-expiry section (the zeros).
        let image: Vec<u8> = unhex(
            "4b495649444230311000000001000000680a03000000010000006101000000310100\
             0000620100000032010000006301000000330200000001000000617bd8c32cbb03\
             00000100000062e7dbc32cbb03",
        )
        .into_iter()
        .chain(std::iter::repeat_n(0u8, 66))
        .collect();
        let payload = unhex(
            "0a030000000100000061010000003101000000620100000032010000006301000000\
             330200000001000000617bd8c32cbb0300000100000062e7dbc32cbb0300000a00\
             a003f06b3b4b048d",
        );
        let want = |value: &KiviDBValue| {
            let KiviDBValue::HashEx(hash) = value else {
                panic!("not a hash with field TTLs");
            };
            let hash = hash.read();
            assert_eq!(hash.fields.len(), 3);
            assert_eq!(hash.expiries.get("a"), Some(&4_102_444_800_123));
            assert_eq!(hash.expiries.get("b"), Some(&4_102_444_800_999));
            assert_eq!(hash.expiries.get("c"), None);
        };
        let loaded = load_snapshot_from(&image[..]).unwrap();
        want(&loaded.dbs[0][&b"h"[..]]);
        let restored = restore_payload(&payload).expect("the payload restores");
        want(&restored);
        // Written back as 1.2.0 wrote it, but for the order of the two
        // deadlines, which a hash map does not keep.
        let again = dump_payload(&restored).unwrap();
        assert_eq!(again.len(), payload.len());
        want(&restore_payload(&again).unwrap());
    }

    /// Type 24, a hash table: the soonest deadline, then for each field its
    /// deadline less the soonest one, plus 1, its name and its value.
    #[test]
    fn a_redis_rdb_hash_keeps_each_deadline_exactly() {
        let mut want: Vec<u64> = deadlines()
            .into_iter()
            .filter(|at| *at <= crate::commands::helpers::MAX_FIELD_DEADLINE_MS as u64)
            .collect();
        want.sort_unstable();
        let soonest = want[0];
        let mut rdb = Vec::new();
        rdb.extend_from_slice(&(soonest as i64).to_le_bytes());
        rdb_write_length(&mut rdb, want.len());
        for (i, at) in want.iter().enumerate() {
            rdb_write_length(&mut rdb, (at - soonest + 1) as usize);
            let field = format!("f{i}");
            rdb_write_length(&mut rdb, field.len());
            rdb.extend_from_slice(field.as_bytes());
            rdb_write_length(&mut rdb, 1);
            rdb.push(b'v');
        }
        let back = rdb_read_hash_with_ttls(&mut &rdb[..], 24).unwrap();
        assert_eq!(read_back(&back, want.len()), want);
    }
}

#[cfg(test)]
mod expiry_section_tests {
    use super::*;

    fn string(v: &str) -> KiviDBValue {
        KiviDBValue::String(SharedBytes::from(v.as_bytes()))
    }

    fn image(maps: &[HashMap<Key, KiviDBValue>], expiries: &[HashMap<Key, u64>]) -> Vec<u8> {
        let mut out = Vec::new();
        write_kdb_header(&mut out, maps.len() as u32).unwrap();
        for map in maps {
            for (k, v) in map {
                write_kdb_entry(&mut out, k, v.view()).unwrap();
            }
            write_kdb_db_end(&mut out).unwrap();
        }
        write_kdb_expiry_maps(&mut out, expiries).unwrap();
        out
    }

    #[test]
    fn expiries_round_trip_per_database() {
        let far = unix_ms_now() + 3_600_000;
        let db0 = HashMap::from([(Key::from("a"), string("1")), (Key::from("b"), string("2"))]);
        let db1 = HashMap::from([(Key::from("c"), string("3"))]);
        let exp = vec![
            HashMap::from([(Key::from("a"), far)]),
            HashMap::from([(Key::from("c"), far + 1)]),
        ];
        let loaded = load_snapshot_from(&image(&[db0, db1], &exp)[..]).unwrap();
        assert_eq!(loaded.expiries[0].get(&b"a"[..]), Some(&far));
        assert_eq!(loaded.expiries[0].get(&b"b"[..]), None);
        assert_eq!(loaded.expiries[1].get(&b"c"[..]), Some(&(far + 1)));
    }

    /// The whole point of persisting an expiry is that it is honoured: a key
    /// whose time passed while the image sat on disk must not come back.
    #[test]
    fn expired_keys_are_dropped_at_load() {
        let db0 = HashMap::from([
            (Key::from("live"), string("1")),
            (Key::from("dead"), string("2")),
        ]);
        let exp = vec![HashMap::from([
            (Key::from("live"), unix_ms_now() + 60_000),
            (Key::from("dead"), unix_ms_now().saturating_sub(1)),
        ])];
        let loaded = load_snapshot_from(&image(&[db0], &exp)[..]).unwrap();
        assert!(loaded.dbs[0].contains_key(&b"live"[..]));
        assert!(!loaded.dbs[0].contains_key(&b"dead"[..]));
        assert!(!loaded.expiries[0].contains_key(&b"dead"[..]));
    }

    /// An expiry for a key that is not in the image is dropped rather than
    /// installed, where it would attach to whatever later takes that name.
    #[test]
    fn orphan_expiries_are_not_installed() {
        let db0 = HashMap::from([(Key::from("a"), string("1"))]);
        let exp = vec![HashMap::from([(
            Key::from("ghost"),
            unix_ms_now() + 60_000,
        )])];
        let loaded = load_snapshot_from(&image(&[db0], &exp)[..]).unwrap();
        assert!(loaded.expiries[0].is_empty());
    }

    #[test]
    fn an_expired_hash_drops_its_key_expiry() {
        let mut hash = crate::types::HashInner::new();
        hash.fields.insert_bytes("field", b"value");
        hash.expiries
            .insert("field", crate::types::field_now() - 1_000);
        let db0 = HashMap::from([(
            Key::from("hxgone"),
            KiviDBValue::HashEx(Arc::new(parking_lot::RwLock::new(hash))),
        )]);
        let exp = vec![HashMap::from([(
            Key::from("hxgone"),
            unix_ms_now() + 60_000,
        )])];

        let loaded = load_snapshot_from(&image(&[db0], &exp)[..]).unwrap();
        assert!(!loaded.dbs[0].contains_key(&b"hxgone"[..]));
        assert!(!loaded.expiries[0].contains_key(&b"hxgone"[..]));
    }

    /// A hash field past its deadline: dropped by a load of its own, kept
    /// with its deadline by one with fields held (under an AOF, a replica's),
    /// for the `HDEL` that follows; kept by `RESTORE` always, which every
    /// reader of the stream runs at its own moment.
    #[test]
    fn a_past_field_is_kept_where_fields_are_held_and_by_restore() {
        let hash = || {
            let mut hash = crate::types::HashInner::new();
            hash.fields.insert_bytes("gone", b"1");
            hash.fields.insert_bytes("live", b"2");
            hash.expiries
                .insert("gone", crate::types::field_now() - 1_000);
            KiviDBValue::HashEx(Arc::new(parking_lot::RwLock::new(hash)))
        };
        let fields_of = |value: &KiviDBValue| match value {
            KiviDBValue::HashEx(h) => {
                let h = h.read();
                let mut f: Vec<(String, bool)> = h
                    .fields
                    .keys()
                    .map(|k| {
                        (
                            String::from_utf8(k.to_vec()).unwrap(),
                            h.expiries.contains_key(k),
                        )
                    })
                    .collect();
                f.sort();
                f
            }
            _ => panic!("not a hash with field TTLs"),
        };
        let image_of = || image(&[HashMap::from([(Key::from("h"), hash())])], &[]);
        let loaded = load_snapshot_from(&image_of()[..]).unwrap();
        assert_eq!(
            fields_of(&loaded.dbs[0][&b"h"[..]]),
            [("live".to_string(), false)]
        );
        {
            let _hold = crate::expiry::hold();
            let loaded = load_snapshot_from(&image_of()[..]).unwrap();
            assert_eq!(
                fields_of(&loaded.dbs[0][&b"h"[..]]),
                [("gone".to_string(), true), ("live".to_string(), false)]
            );
        }
        let restored = restore_payload(&dump_payload(&hash()).unwrap()).unwrap();
        let fields = fields_of(&restored);
        assert_eq!(
            fields,
            [("gone".to_string(), true), ("live".to_string(), false)]
        );
        if let KiviDBValue::HashEx(h) = &restored {
            assert!(h.read().has_due(crate::types::field_now()));
        }
    }

    /// An image with no expiry section — everything written before this
    /// section existed — still loads, with every key permanent as before.
    #[test]
    fn image_without_an_expiry_section_loads() {
        let db0 = HashMap::from([(Key::from("a"), string("1"))]);
        let loaded = load_snapshot_from(&image(&[db0], &[])[..]).unwrap();
        assert_eq!(loaded.dbs[0].len(), 1);
        assert_eq!(loaded.expiries.len(), 1);
        assert!(loaded.expiries[0].is_empty());
    }

    /// A torn expiry section fails the load, as a torn section of any kind
    /// does (#474): half the TTLs silently missing is worse than a loud error.
    #[test]
    fn a_truncated_expiry_section_fails_the_load() {
        let db0 = HashMap::from([(Key::from("a"), string("1"))]);
        let exp = vec![HashMap::from([(Key::from("a"), unix_ms_now() + 60_000)])];
        let full = image(&[db0], &exp);
        assert!(load_snapshot_from(&full[..full.len() - 3]).is_err());
    }

    /// `write_snapshot` replaces the file atomically: a save that
    /// fails must leave the previous snapshot intact, not a truncated file.
    #[test]
    fn snapshot_file_is_replaced_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dump.kdb");
        let path_s = path.to_str().unwrap();
        let first = vec![HashMap::from([(Key::from("a"), string("1"))])];
        write_snapshot(path_s, &first, None).unwrap();
        let second = vec![HashMap::from([
            (Key::from("a"), string("1")),
            (Key::from("b"), string("2")),
        ])];
        write_snapshot(path_s, &second, None).unwrap();

        assert_eq!(load_snapshot(path_s).unwrap().dbs[0].len(), 2);
        // No temp files left behind.
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }
}

#[cfg(test)]
mod field_option_tests {
    use super::*;
    use crate::vector::{
        DistanceMetric, FieldOptions, FieldType, IndexOn, IndexSchema, SchemaField, VectorAlgo,
        VectorType,
    };

    /// Field options and stopwords come back with the index.
    #[test]
    fn field_options_survive_a_snapshot() {
        let field = |name: &str, field_type: FieldType, words: &[&str]| {
            let mut options = FieldOptions::default();
            let words: Vec<&[u8]> = words.iter().map(|w| w.as_bytes()).collect();
            let mut at = 0;
            options.consume(name, &field_type, &words, &mut at).unwrap();
            assert_eq!(at, words.len());
            SchemaField {
                name: name.into(),
                field_type,
                options,
            }
        };
        let mut aliased = field("$.price", FieldType::Numeric, &["SORTABLE", "UNF"]);
        aliased.options.alias = Some("price".into());
        let def = IndexSchema {
            name: "idx".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec!["p:".into()],
            fields: vec![
                field(
                    "title",
                    FieldType::Text,
                    &["WEIGHT", "2.5", "NOSTEM", "SORTABLE"],
                ),
                field("tags", FieldType::Tag, &["SEPARATOR", ";", "CASESENSITIVE"]),
                aliased,
                field("plain", FieldType::Text, &[]),
            ],
            aliases: Vec::new(),
            stopwords: Some(vec!["foo".into(), "bar".into()]),
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: None,
        }
        .into_def();
        let expected: Vec<(String, FieldOptions)> = def
            .fields
            .iter()
            .map(|f| (f.name.clone(), f.options.clone()))
            .collect();
        let store = crate::vector::new_index_store();
        store.write().insert("idx".into(), def);
        // An index with nothing to say takes no room in the section.
        let bare = IndexSchema {
            name: "bare".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec![],
            fields: vec![field("t", FieldType::Text, &[])],
            aliases: Vec::new(),
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: None,
        }
        .into_def();
        store.write().insert("bare".into(), bare);

        let mut image = Vec::new();
        write_kdb_image(
            &mut image,
            &[HashMap::<Key, KiviDBValue>::new()],
            Some(&store),
        )
        .unwrap();
        let loaded = load_snapshot_from(image.as_slice()).unwrap();

        let idx = loaded
            .index_schemas
            .iter()
            .find(|s| s.name == "idx")
            .unwrap();
        let got: Vec<(String, FieldOptions)> = idx
            .fields
            .iter()
            .map(|f| (f.name.clone(), f.options.clone()))
            .collect();
        assert_eq!(got, expected);
        assert_eq!(
            idx.stopwords,
            Some(vec!["foo".to_string(), "bar".to_string()])
        );
        let bare = loaded
            .index_schemas
            .iter()
            .find(|s| s.name == "bare")
            .unwrap();
        assert_eq!(bare.fields[0].options, FieldOptions::default());
        assert_eq!(bare.stopwords, None);
    }

    /// A GEO field (#1004) comes back as one, `AS` name and options too, and
    /// an image that holds one is refused by a reader that does not know
    /// GEO fields: every reader before them reads the type byte as TEXT,
    /// then meets the marker as an option TEXT does not take. Here that
    /// reading is made by turning the type byte into TEXT's.
    #[test]
    fn a_geo_field_survives_a_snapshot_and_older_readers_refuse_it() {
        let mut geo = SchemaField {
            name: "loc".into(),
            field_type: FieldType::Geo,
            options: FieldOptions::default(),
        };
        geo.options.alias = Some("where".into());
        geo.options.sortable = true;
        let plain = SchemaField {
            name: "at".into(),
            field_type: FieldType::Geo,
            options: FieldOptions::default(),
        };
        let def = IndexSchema {
            name: "places".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec![],
            fields: vec![geo, plain],
            aliases: Vec::new(),
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: None,
        }
        .into_def();
        let store = crate::vector::new_index_store();
        store.write().insert("places".into(), def);
        let mut image = Vec::new();
        write_kdb_image(
            &mut image,
            &[HashMap::<Key, KiviDBValue>::new()],
            Some(&store),
        )
        .unwrap();

        let loaded = load_snapshot_from(image.as_slice()).unwrap();
        let schema = &loaded.index_schemas[0];
        for field in &schema.fields {
            assert!(matches!(field.field_type, FieldType::Geo), "{}", field.name);
        }
        assert_eq!(schema.fields[0].options.alias.as_deref(), Some("where"));
        assert!(schema.fields[0].options.sortable);
        assert_eq!(schema.fields[1].options, FieldOptions::default());

        // As a reader that does not know GEO fields reads it.
        let mut older = image.clone();
        for name in ["loc", "at"] {
            let mut pattern = (name.len() as u32).to_le_bytes().to_vec();
            pattern.extend_from_slice(name.as_bytes());
            pattern.push(SCHEMA_FIELD_GEO);
            let at = older
                .windows(pattern.len())
                .position(|w| w == pattern.as_slice())
                .unwrap_or_else(|| panic!("no type byte for {name}"));
            older[at + pattern.len() - 1] = SCHEMA_FIELD_TEXT;
        }
        let Err(refused) = load_snapshot_from(older.as_slice()) else {
            panic!("an older reader loaded an image with a GEO field");
        };
        let refused = refused.to_string();
        assert!(refused.contains("unknown option `GEO`"), "{refused}");

        // And a GEO field's options without the marker are refused too.
        let at = image
            .windows(GEO_FIELD_MARKER.len())
            .rposition(|w| w == GEO_FIELD_MARKER.as_bytes())
            .unwrap();
        let mut unmarked = image.clone();
        unmarked[at..at + 3].copy_from_slice(b"XYZ");
        assert!(load_snapshot_from(unmarked.as_slice()).is_err());
    }

    /// A GEOSHAPE field comes back with its coordinate system; a reader
    /// that does not know the type refuses the image; and one whose field
    /// options do not give the coordinate system is refused, not taken for
    /// SPHERICAL.
    #[test]
    fn geoshape_fields_survive_a_snapshot() {
        let shape = |name: &str, flat: bool| SchemaField {
            name: name.into(),
            field_type: FieldType::GeoShape { flat },
            options: FieldOptions::default(),
        };
        let def = IndexSchema {
            name: "shapes".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec![],
            fields: vec![shape("flatg", true), shape("roundg", false)],
            aliases: Vec::new(),
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: None,
        }
        .into_def();
        let store = crate::vector::new_index_store();
        store.write().insert("shapes".into(), def);
        let mut image = Vec::new();
        write_kdb_image(
            &mut image,
            &[HashMap::<Key, KiviDBValue>::new()],
            Some(&store),
        )
        .unwrap();
        let loaded = load_snapshot_from(image.as_slice()).unwrap();
        let fields = &loaded.index_schemas[0].fields;
        assert!(matches!(
            fields[0].field_type,
            FieldType::GeoShape { flat: true }
        ));
        assert!(matches!(
            fields[1].field_type,
            FieldType::GeoShape { flat: false }
        ));

        let named = |name: &str| {
            let mut pattern = (name.len() as u32).to_le_bytes().to_vec();
            pattern.extend_from_slice(name.as_bytes());
            pattern
        };
        // As a reader that does not know GEOSHAPE fields reads it.
        let mut older = image.clone();
        for name in ["flatg", "roundg"] {
            let mut pattern = named(name);
            pattern.push(SCHEMA_FIELD_GEOSHAPE);
            let at = older
                .windows(pattern.len())
                .position(|w| w == pattern.as_slice())
                .unwrap_or_else(|| panic!("no type byte for {name}"));
            older[at + pattern.len() - 1] = SCHEMA_FIELD_TEXT;
        }
        let refused = load_snapshot_from(older.as_slice())
            .err()
            .unwrap()
            .to_string();
        assert!(refused.contains("unknown option `GEOSHAPE`"), "{refused}");

        // The options of `flatg` under another name: it has none.
        let pattern = named("flatg");
        let at = image
            .windows(pattern.len())
            .rposition(|w| w == pattern.as_slice())
            .unwrap();
        let mut unnamed = image.clone();
        unnamed[at + pattern.len() - 1] = b'X';
        let refused = load_snapshot_from(unnamed.as_slice())
            .err()
            .unwrap()
            .to_string();
        assert!(
            refused.contains("without its coordinate system"),
            "{refused}"
        );
    }

    /// `LANGUAGE` and `LANGUAGE_FIELD` come back with the index; an index
    /// in English takes no room.
    #[test]
    fn index_language_survives_a_snapshot() {
        use crate::vector::stem::{Language, LanguageOptions};
        let index = |name: &str, language: LanguageOptions| {
            IndexSchema {
                name: name.into(),
                db_index: 0,
                on: IndexOn::Hash,
                prefixes: vec![],
                fields: vec![SchemaField {
                    name: "t".into(),
                    field_type: FieldType::Text,
                    options: FieldOptions::default(),
                }],
                aliases: Vec::new(),
                stopwords: None,
                synonyms: Default::default(),
                language,
                default_score: 1.0,
                score_field: None,
                nofreqs: false,
                filter: None,
            }
            .into_def()
        };
        let german = LanguageOptions {
            language: Language::German,
            field: Some("lang".into()),
        };
        let store = crate::vector::new_index_store();
        store
            .write()
            .insert("de".into(), index("de", german.clone()));
        store
            .write()
            .insert("en".into(), index("en", LanguageOptions::default()));
        let mut image = Vec::new();
        write_kdb_image(
            &mut image,
            &[HashMap::<Key, KiviDBValue>::new()],
            Some(&store),
        )
        .unwrap();
        let loaded = load_snapshot_from(image.as_slice()).unwrap();
        let of = |name: &str| {
            loaded
                .index_schemas
                .iter()
                .find(|s| s.name == name)
                .unwrap()
                .language
                .clone()
        };
        assert_eq!(of("de"), german);
        assert_eq!(of("en"), LanguageOptions::default());

        // Without the section (an image of an older release), the index is
        // English.
        let mut bare = Vec::new();
        let empty = crate::vector::new_index_store();
        empty
            .write()
            .insert("de".into(), index("de", LanguageOptions::default()));
        write_kdb_image(
            &mut bare,
            &[HashMap::<Key, KiviDBValue>::new()],
            Some(&empty),
        )
        .unwrap();
        assert!(!bare.windows(8).any(|w| w == KDB_LANGUAGE_MAGIC));
    }

    /// An index with a text field `t`, and `SCORE` and `SCORE_FIELD` as given.
    fn score_index(
        name: &str,
        default_score: f64,
        score_field: Option<&str>,
    ) -> crate::vector::IndexDef {
        IndexSchema {
            name: name.into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec![],
            fields: vec![SchemaField {
                name: "t".into(),
                field_type: FieldType::Text,
                options: FieldOptions::default(),
            }],
            aliases: Vec::new(),
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score,
            score_field: score_field.map(str::to_string),
            nofreqs: false,
            filter: None,
        }
        .into_def()
    }

    /// The magic of every section an image can carry, and its name.
    const EVERY_SECTION: [(&str, &[u8; 8]); 12] = [
        ("index", KDB_INDEX_MAGIC),
        ("HNSW", KDB_HNSW_MAGIC),
        ("expiry", KDB_EXPIRY_MAGIC),
        ("alias", KDB_ALIAS_MAGIC),
        ("field options", KDB_FIELD_OPTIONS_MAGIC),
        ("synonyms", KDB_SYNONYMS_MAGIC),
        ("vector types", KDB_VECTOR_TYPES_MAGIC),
        ("functions", KDB_FUNCTIONS_MAGIC),
        ("language", KDB_LANGUAGE_MAGIC),
        ("score", KDB_SCORE_MAGIC),
        ("NOFREQS", KDB_NOFREQS_MAGIC),
        ("document order", KDB_ORDER_MAGIC),
    ];

    /// An image that holds every section an image can carry: one key with a
    /// time to live, indexes with an HNSW field, an alias, field options,
    /// synonyms, a language and a score, function libraries, and documents
    /// in an index.
    fn image_with_every_section() -> Vec<u8> {
        let index = score_index;
        let mut synonyms = crate::vector::SynonymGroups::new();
        synonyms.insert("car".into(), vec!["automobile".into()]);
        let scored = IndexSchema {
            name: "scored".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec!["scored:".into()],
            fields: vec![
                SchemaField {
                    name: "t".into(),
                    field_type: FieldType::Text,
                    options: FieldOptions::default(),
                },
                SchemaField {
                    name: "v".into(),
                    field_type: FieldType::Vector {
                        algo: VectorAlgo::Hnsw {
                            m: 16,
                            ef_construction: 64,
                            ef_runtime: 10,
                        },
                        dim: 4,
                        metric: DistanceMetric::L2,
                        data_type: VectorType::Float64,
                    },
                    options: FieldOptions::default(),
                },
            ],
            aliases: Vec::new(),
            stopwords: Some(vec!["the".into()]),
            synonyms,
            language: crate::vector::stem::LanguageOptions {
                language: crate::vector::stem::Language::German,
                field: Some("lang".into()),
            },
            default_score: 0.25,
            score_field: Some("rank".into()),
            nofreqs: true,
            filter: None,
        }
        .into_def();
        let store = crate::vector::new_index_store();
        {
            let mut store = store.write();
            store.insert("scored".into(), scored.clone());
            store.insert("scored-alias".into(), scored);
            store.insert("plain".into(), index("plain", 1.0, None));
            store.insert("empty".into(), index("empty", 1.0, Some("")));
            let fields = [("t".to_string(), std::sync::Arc::from(&b"words"[..]))];
            let mut postings = store.get("plain").unwrap().postings.write();
            for key in ["plain:b", "plain:a"] {
                postings.write(key, &fields, true);
            }
        }

        let db = crate::store::new_store(1);
        let key = "scored:1";
        crate::store::get_shard(&db[0], key)
            .write()
            .insert_str_expiring(key, b"hello", Some(unix_ms_now() + 3_600_000));
        let mut frozen = freeze_dataset_for_disk(&db, Some(&store)).unwrap();
        // Include the function section even in a build without Lua, so the
        // ordering covers every section an image can carry.
        frozen.functions = Some(std::sync::Arc::from(&b"KVFN payload"[..]));
        frozen.into_payload().unwrap()
    }

    /// `SCORE` and `SCORE_FIELD` come back with the index; an index that
    /// sets neither takes no room.
    #[test]
    fn index_score_survives_a_snapshot() {
        let index = score_index;
        let image = image_with_every_section();

        let score_at = image
            .windows(8)
            .position(|w| w == KDB_SCORE_MAGIC)
            .expect("score section");
        for &(name, magic) in &EVERY_SECTION[..EVERY_SECTION.len() - 3] {
            let at = image
                .windows(8)
                .position(|w| w == magic)
                .unwrap_or_else(|| panic!("{name} section"));
            assert!(
                at < score_at,
                "{name} section comes after the score section"
            );
        }
        let nofreqs_at = image
            .windows(8)
            .position(|w| w == KDB_NOFREQS_MAGIC)
            .expect("NOFREQS section");
        assert!(score_at < nofreqs_at);
        for &(name, magic) in &EVERY_SECTION[..EVERY_SECTION.len() - 2] {
            let at = image.windows(8).position(|w| w == magic).unwrap();
            assert!(
                at < nofreqs_at,
                "{name} section comes after the NOFREQS section"
            );
        }
        // The document order section is the last: a release that does not
        // know it stops there and reads everything before it.
        let order_at = image
            .windows(8)
            .position(|w| w == KDB_ORDER_MAGIC)
            .expect("document order section");
        for &(name, magic) in &EVERY_SECTION[..EVERY_SECTION.len() - 1] {
            let at = image.windows(8).position(|w| w == magic).unwrap();
            assert!(
                at < order_at,
                "{name} section comes after the document order section"
            );
        }

        let loaded = load_snapshot_from(image.as_slice()).unwrap();
        let of = |name: &str| {
            loaded
                .index_schemas
                .iter()
                .find(|s| s.name == name)
                .unwrap()
        };
        assert_eq!(of("scored").default_score, 0.25);
        assert_eq!(of("scored").score_field.as_deref(), Some("rank"));
        assert_eq!(of("plain").default_score, 1.0);
        assert_eq!(of("plain").score_field, None);
        assert_eq!(of("empty").default_score, 1.0);
        assert_eq!(of("empty").score_field.as_deref(), Some(""));
        assert!(of("scored").nofreqs);
        assert!(!of("plain").nofreqs && !of("empty").nofreqs);
        let plain: Vec<&str> = loaded
            .document_orders
            .iter()
            .find(|(name, _)| name == "plain")
            .map(|(_, keys)| {
                keys.iter()
                    .map(|key| std::str::from_utf8(key).unwrap())
                    .collect()
            })
            .unwrap();
        assert_eq!(plain, ["plain:b", "plain:a"], "first written first");

        // Without the section (an image of an older release), the defaults.
        let mut bare = Vec::new();
        let empty = crate::vector::new_index_store();
        empty
            .write()
            .insert("plain".into(), index("plain", 1.0, None));
        write_kdb_image(
            &mut bare,
            &[HashMap::<Key, KiviDBValue>::new()],
            Some(&empty),
        )
        .unwrap();
        assert!(!bare.windows(8).any(|w| w == KDB_SCORE_MAGIC));
        assert!(!bare.windows(8).any(|w| w == KDB_NOFREQS_MAGIC));
        assert!(!bare.windows(8).any(|w| w == KDB_FILTER_MAGIC));
        // No index holds a document: no order to keep.
        assert!(!bare.windows(8).any(|w| w == KDB_ORDER_MAGIC));
    }

    #[test]
    fn filter_section_roundtrips() {
        let store = crate::vector::new_index_store();
        let def = IndexSchema {
            name: "filtered".into(),
            db_index: 0,
            on: IndexOn::Hash,
            prefixes: vec!["f:".into()],
            fields: vec![SchemaField {
                name: "t".into(),
                field_type: FieldType::Text,
                options: FieldOptions::default(),
            }],
            aliases: Vec::new(),
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: Some("@active == 1".into()),
        }
        .into_def();
        store.write().insert("filtered".into(), def);
        let mut image = Vec::new();
        write_kdb_image(
            &mut image,
            &[HashMap::<Key, KiviDBValue>::new()],
            Some(&store),
        )
        .unwrap();
        assert!(image.windows(8).any(|w| w == KDB_FILTER_MAGIC));
        let loaded = load_snapshot_from(image.as_slice()).unwrap();
        assert_eq!(
            loaded.index_schemas[0].filter.as_deref(),
            Some("@active == 1")
        );

        // One whose filter does not read is there, and holds no document.
        let loaded_schema = load_snapshot_from(image.as_slice())
            .unwrap()
            .index_schemas
            .remove(0);
        let mut bad_image = image;
        let needle = b"@active == 1";
        let pos = bad_image
            .windows(needle.len())
            .position(|w| w == needle)
            .unwrap();
        bad_image[pos..pos + needle.len()].copy_from_slice(b"@active == )");
        let mut loaded = load_snapshot_from(bad_image.as_slice()).unwrap();
        let schema = loaded.index_schemas.remove(0);
        assert_eq!(schema.filter.as_deref(), Some("@active == )"));
        let fields = [("active".to_string(), std::sync::Arc::from(&b"1"[..]))];
        let accepts = |schema: IndexSchema| {
            crate::vector::matches_filter_pairs(&schema.into_def(), "k", &fields)
        };
        assert!(!accepts(schema));
        assert!(accepts(loaded_schema));
    }

    /// An image of no keys with `section` after it.
    fn image_with_order_section(section: &[u8]) -> Vec<u8> {
        let mut image = Vec::new();
        write_kdb_image(&mut image, &[HashMap::<Key, KiviDBValue>::new()], None).unwrap();
        image.extend_from_slice(section);
        image
    }

    /// A document order section of one index, `name`, claiming `count` keys
    /// and holding `keys`.
    fn order_section(name: &[u8], count: u64, keys: &[&[u8]]) -> Vec<u8> {
        let mut section = KDB_ORDER_MAGIC.to_vec();
        section.extend_from_slice(&1u32.to_le_bytes());
        write_bytes(&mut section, name).unwrap();
        section.extend_from_slice(&count.to_le_bytes());
        for key in keys {
            write_bytes(&mut section, key).unwrap();
        }
        section
    }

    #[test]
    fn a_document_order_section_that_cannot_be_read_is_refused() {
        // Whole, of an index the image does not hold: read, and of no use.
        let image = image_with_order_section(&order_section(b"nope", 2, &[b"a", b"b"]));
        let loaded = load_snapshot_bytes(&image).unwrap();
        assert_eq!(loaded.document_orders.len(), 1);
        let store = crate::vector::new_index_store();
        crate::vector::restore_document_orders(&store, loaded.document_orders);
        assert!(store.read().is_empty());
        assert!(verify_snapshot(&image).is_ok());

        // A key that is not text: refused, not loaded.
        let image = image_with_order_section(&order_section(b"ix", 1, &[b"\xff\xfe"]));
        let err = load_snapshot_bytes(&image)
            .err()
            .expect("a key that is not text loaded");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData, "{err}");

        // More keys claimed than there are: cut short.
        let image = image_with_order_section(&order_section(b"ix", 5, &[b"a"]));
        let err = load_snapshot_bytes(&image)
            .err()
            .expect("a short section loaded");
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof, "{err}");
        assert!(verify_snapshot(&image).is_err());
    }

    #[test]
    fn an_index_a_walk_is_filling_has_no_order_in_the_snapshot() {
        let store = crate::vector::new_index_store();
        store
            .write()
            .insert("plain".into(), score_index("plain", 1.0, None));
        let fields = [("t".to_string(), std::sync::Arc::from(&b"words"[..]))];
        let image = |store: &crate::vector::IndexStore| {
            let mut image = Vec::new();
            write_kdb_image(
                &mut image,
                &[HashMap::<Key, KiviDBValue>::new()],
                Some(store),
            )
            .unwrap();
            load_snapshot_bytes(&image).unwrap().document_orders
        };
        {
            let guard = store.read();
            let mut postings = guard.get("plain").unwrap().postings.write();
            postings.begin_walk();
            postings.write_doc("plain:b", &crate::types::HashFields::default());
            postings.write("plain:a", &fields, true);
        }
        // Some of its documents have no place yet: none is written.
        assert!(image(&store).is_empty());
        store
            .read()
            .get("plain")
            .unwrap()
            .postings
            .write()
            .end_walk();
        let orders = image(&store);
        let keys: Vec<&str> = orders[0]
            .1
            .iter()
            .map(|k| std::str::from_utf8(k).unwrap())
            .collect();
        assert_eq!(keys, ["plain:b", "plain:a"]);
    }

    /// An image cut anywhere inside a section after its databases, in its
    /// magic or in its body, is refused, loaded or verified, and says it is
    /// cut short (#474). The index, HNSW and alias sections were read
    /// best-effort: cut inside one, the image loaded without its indexes, and
    /// without the TTLs and libraries stored after it.
    #[test]
    fn an_image_cut_inside_any_section_is_refused() {
        let image = image_with_every_section();
        assert!(load_snapshot_bytes(&image).is_ok());
        let mut starts: Vec<(&str, usize)> = EVERY_SECTION
            .iter()
            .map(|(name, magic)| {
                let at = image
                    .windows(8)
                    .position(|w| w == *magic)
                    .unwrap_or_else(|| panic!("no {name} section"));
                (*name, at)
            })
            .collect();
        starts.sort_by_key(|&(_, at)| at);
        for (i, &(name, at)) in starts.iter().enumerate() {
            let end = starts.get(i + 1).map_or(image.len(), |&(_, next)| next);
            let mut cuts = vec![at + 1, at + 4, at + 7, at + 8, at + 9, at + 12];
            cuts.extend([(at + end) / 2, end - 2, end - 1]);
            cuts.retain(|&cut| cut > at && cut < end);
            cuts.dedup();
            for cut in cuts {
                let torn = &image[..cut];
                let err = load_snapshot_bytes(torn)
                    .err()
                    .unwrap_or_else(|| panic!("the {name} section cut at {cut} loaded"));
                assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof, "{name} at {cut}");
                assert!(
                    err.to_string().contains("cut short"),
                    "{name} at {cut}: {err}"
                );
                assert!(load_snapshot_from(torn).is_err(), "{name} at {cut}");
                assert!(verify_snapshot(torn).is_err(), "{name} at {cut}");
            }
        }
    }

    /// An index section that is all there but cannot be used, an index whose
    /// name is not UTF-8, is refused, as one the image ends inside is: it was
    /// passed over, and the scan ended there, with every TTL and function
    /// library stored after it (#474).
    #[test]
    fn a_whole_but_unusable_index_section_is_refused() {
        let mut whole = Vec::new();
        write_kdb_header(&mut whole, 1).unwrap();
        let value = KiviDBValue::String(SharedBytes::from(&b"1"[..]));
        write_kdb_entry(&mut whole, "a", value.view()).unwrap();
        write_kdb_db_end(&mut whole).unwrap();
        let mut unusable = whole.clone();
        unusable.extend_from_slice(KDB_INDEX_MAGIC);
        unusable.extend(1u32.to_le_bytes());
        unusable.extend(1u32.to_le_bytes());
        unusable.push(0xFF);
        unusable.extend(0u32.to_le_bytes());
        let err = load_snapshot_bytes(&unusable).err().expect("loaded");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(
            err.to_string().contains("index section cannot be used"),
            "{err}"
        );
        assert!(load_snapshot_from(unusable.as_slice()).is_err());
        assert!(verify_snapshot(&unusable).is_err());

        let mut cut = whole.clone();
        cut.extend_from_slice(KDB_INDEX_MAGIC);
        cut.extend(1u32.to_le_bytes());
        cut.extend(5u32.to_le_bytes());
        cut.extend(b"ab");
        assert!(load_snapshot_bytes(&cut).is_err());
        assert!(verify_snapshot(&cut).is_err());
    }
}

#[cfg(test)]
mod verify_tests {
    use super::*;

    fn image(keys: usize) -> Vec<u8> {
        let mut map: HashMap<Key, KiviDBValue> = HashMap::new();
        for i in 0..keys {
            map.insert(
                Key::from(format!("key:{i}")),
                KiviDBValue::String(SharedBytes::from(format!("value {i}").as_bytes())),
            );
        }
        let mut out = Vec::new();
        write_kdb_image(&mut out, &[map, HashMap::new()], None).unwrap();
        out
    }

    /// A replica must
    /// know a payload is whole before it lets go of what it has.
    #[test]
    fn a_whole_image_verifies_and_a_damaged_one_does_not() {
        let whole = image(500);
        assert_eq!(verify_snapshot(whole.as_slice()).unwrap(), 500);
        assert_eq!(verify_snapshot(image(0).as_slice()).unwrap(), 0);

        // Cut anywhere — in a key, in a value, between two entries, between
        // two databases — it is refused.
        for cut in [
            9,
            12,
            13,
            40,
            200,
            whole.len() / 2,
            whole.len() - 5,
            whole.len() - 1,
        ] {
            assert!(
                verify_snapshot(&whole[..cut]).is_err(),
                "an image cut at {cut} of {} verified",
                whole.len()
            );
        }
        // Not an image at all, and one with a value of no known type.
        assert!(verify_snapshot(&b"not a snapshot at all"[..]).is_err());
        let mut damaged = whole.clone();
        let tag_at = 8 + 4 + 4 + "key:".len() + 1;
        let position = damaged
            .iter()
            .enumerate()
            .skip(tag_at)
            .find(|(_, b)| **b == TAG_STRING)
            .map(|(i, _)| i)
            .unwrap();
        damaged[position] = 0xEE;
        assert!(verify_snapshot(damaged.as_slice()).is_err());

        // Verifying keeps nothing, and loading still loads.
        let loaded = load_snapshot_from(whole.as_slice()).unwrap();
        assert_eq!(loaded.dbs[0].len(), 500);

        // Loading refuses a cut image as verifying does, the one cut between
        // two entries too: it used to load the keys before the cut (#444).
        for cut in [12, 13, 40, whole.len() / 2] {
            assert!(
                load_snapshot_from(&whole[..cut]).is_err(),
                "an image cut at {cut} of {} loaded",
                whole.len()
            );
        }
        // One key, in the first of two databases: cut after the key, and
        // after the first database's end.
        let one = image(1);
        let entry = 4 + "key:0".len() + 1 + 4 + "value 0".len();
        assert!(load_snapshot_from(&one[..8 + 4 + entry + 8]).is_ok());
        assert!(load_snapshot_from(&one[..8 + 4 + entry]).is_err());
        assert!(load_snapshot_from(&one[..8 + 4 + entry + 4]).is_err());
    }

    /// The table-driven CRC64 that checks RDB files is Redis's.
    #[test]
    fn the_rdb_checksum_is_redis_crc64() {
        assert_eq!(redis_crc64_update(0, b"123456789"), 0xe9c6_d914_c4b8_d9ca);
        let data: Vec<u8> = (0..5000u32).map(|i| (i * 7919 % 251) as u8).collect();
        assert_eq!(redis_crc64_update(0, &data), redis_crc64(&data));
        let (a, b) = data.split_at(1234);
        assert_eq!(
            redis_crc64_update(redis_crc64_update(0, a), b),
            redis_crc64(&data)
        );
    }
}

#[cfg(test)]
mod function_section_tests {
    use super::*;

    fn image(libraries: Option<&[u8]>) -> Vec<u8> {
        let mut out = Vec::new();
        write_kdb_header(&mut out, 1).unwrap();
        write_kdb_entry(
            &mut out,
            "k",
            KiviDBValue::String(SharedBytes::from(&b"v"[..])).view(),
        )
        .unwrap();
        write_kdb_db_end(&mut out).unwrap();
        write_kdb_expiry_maps(&mut out, &[HashMap::<Key, u64>::new()]).unwrap();
        write_kdb_functions_section(&mut out, libraries).unwrap();
        out
    }

    /// The section brings back the libraries' payload as it was written, and
    /// an image without it, as every image before it was, has none (#70).
    #[test]
    fn the_function_section_round_trips_and_is_optional() {
        let loaded = load_snapshot_from(&image(Some(b"KVFN payload"))[..]).unwrap();
        assert_eq!(loaded.functions.as_deref(), Some(&b"KVFN payload"[..]));
        assert_eq!(loaded.dbs[0].len(), 1);
        assert_eq!(
            load_snapshot_from(&image(None)[..]).unwrap().functions,
            None
        );
    }

    /// A torn section fails the load, rather than bring a node up without
    /// its libraries.
    #[test]
    fn a_torn_function_section_fails_the_load() {
        let full = image(Some(b"KVFN payload"));
        assert!(load_snapshot_from(&full[..full.len() - 3]).is_err());
        assert!(verify_snapshot(&full[..full.len() - 3]).is_err());
    }

    /// What a build without Lua leaves out is named in its warning: the
    /// libraries in the payload, read without Lua (#70).
    #[test]
    fn the_libraries_a_build_without_lua_leaves_out_are_named() {
        let blob = |p: &mut Vec<u8>, s: &str| {
            p.extend((s.len() as u32).to_le_bytes());
            p.extend(s.as_bytes());
        };
        let mut payload = b"KVFN".to_vec();
        payload.extend(1u32.to_le_bytes()); // format version
        payload.extend(2u32.to_le_bytes()); // libraries
        for (name, functions) in [("mylib", &["f", "g"][..]), ("other", &[][..])] {
            blob(&mut payload, name);
            blob(&mut payload, "LUA");
            blob(&mut payload, "#!lua name=...");
            payload.extend((functions.len() as u32).to_le_bytes());
            for function in functions {
                blob(&mut payload, function);
            }
        }
        payload.extend([0u8; 8]); // checksum
        assert_eq!(
            function_library_names(&payload),
            Some(vec!["mylib".to_string(), "other".to_string()])
        );
        assert_eq!(function_library_names(b"KVFN payload"), None);

        // Redis's own layout, as a `dump.rdb`'s libraries are handed on: the
        // names are on each library's first line.
        let redis = redis_function_dump(&[
            b"#!lua name=seven\nredis.register_function('seven', ...)".to_vec(),
            b"#!lua name=counter\n...".to_vec(),
        ])
        .unwrap();
        assert_eq!(
            function_library_names(&redis),
            Some(vec!["seven".to_string(), "counter".to_string()])
        );
        // Sealed with Redis 8.10's RDB version, which every KiviDB reads.
        let footer = &redis[redis.len() - 10..redis.len() - 8];
        assert_eq!(footer, 15u16.to_le_bytes());
    }

    /// A RedisJSON value of an encoding version newer than Redis 8.12's is
    /// refused by name, not read as version 4's.
    #[test]
    fn a_newer_redisjson_encoding_version_is_refused() {
        // The module ID: the name in 6-bit characters, then the version.
        let module_id = |encver: u64| {
            const CHARS: &[u8] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
            let name = b"ReJSON-RL";
            let mut id = 0u64;
            for (i, c) in name.iter().enumerate() {
                let at = CHARS.iter().position(|x| x == c).unwrap() as u64;
                id |= at << (64 - 6 * (i + 1));
            }
            id | encver
        };
        // CBOR for the number 1, as one module string, then the end.
        let value = |encver: u64| {
            let mut out = vec![0x81];
            out.extend_from_slice(&module_id(encver).to_be_bytes());
            out.extend_from_slice(&[5, 1, 0x01, 0]);
            out
        };
        let read = rdb_read_value(&mut &value(4)[..], 7).unwrap();
        assert!(matches!(read, Some(KiviDBValue::Json(_))));
        let Err(err) = rdb_read_value(&mut &value(5)[..], 7) else {
            panic!("read");
        };
        assert!(
            err.to_string().contains("RedisJSON encoding version 5"),
            "{err}"
        );
        assert!(rdb_extensions::is_unrepresentable(&err));
    }

    /// Lengths as `rdbSaveLen` writes them, at each form's edges, read back
    /// as the reader reads them.
    #[test]
    fn rdb_lengths_round_trip_at_each_forms_edges() {
        for len in [0u64, 0x3F, 0x40, 0x3FFF, 0x4000, 0xFFFF_FFFF, 0x1_0000_0000] {
            // The 64-bit form's edge is past a 32-bit usize.
            let Ok(len) = usize::try_from(len) else {
                continue;
            };
            let mut out = Vec::new();
            rdb_write_length(&mut out, len);
            let (read, encoded) = rdb_read_length(&mut &out[..]).unwrap();
            assert_eq!((read, encoded), (len as u64, false), "{len:#x}");
        }
    }

    /// A build without Lua holds the libraries it was given as they came,
    /// and lets them go when it is given none. On a holder of its own: the
    /// server's one is process-global, and every other test here writes
    /// images (tests/functions_without_lua.rs has the server's own).
    #[cfg(not(feature = "lua"))]
    #[test]
    fn a_build_without_lua_keeps_the_libraries_it_was_given() {
        let kept = KeptFunctions::new();
        assert_eq!(kept.get(), None);
        kept.set(Some(std::sync::Arc::from(&b"KVFN payload"[..])));
        assert_eq!(kept.get().as_deref(), Some(&b"KVFN payload"[..]));
        kept.set(None);
        assert_eq!(kept.get(), None);
    }
}

#[cfg(test)]
mod redisjson_cbor_tests {
    use super::cbor_to_json;
    use serde_json::json;

    /// What Redis 8.10 saves for `{"a":1,"b":[1,2]}` and `[1.5,2.5]`: the
    /// arrays as typed arrays (RFC 8746), 8-bit integers and half floats.
    /// They made the whole snapshot unreadable (#157).
    #[test]
    fn typed_arrays_redis_writes_are_read() {
        let object = [
            0xa2, 0x61, 0x61, 0x01, 0x61, 0x62, 0xd8, 0x48, 0x42, 0x01, 0x02,
        ];
        assert_eq!(cbor_to_json(&object).unwrap(), json!({"a": 1, "b": [1, 2]}));
        let halves = [0xd8, 0x54, 0x44, 0x00, 0x3e, 0x00, 0x41];
        assert_eq!(cbor_to_json(&halves).unwrap(), json!([1.5, 2.5]));
    }

    #[test]
    fn every_width_and_order_of_typed_array() {
        // uint32, little-endian: tag 70.
        let u32le = [0xd8, 70, 0x48, 1, 0, 0, 0, 0x2c, 1, 0, 0];
        assert_eq!(cbor_to_json(&u32le).unwrap(), json!([1, 300]));
        // sint64, big-endian: tag 75.
        let mut s64be = vec![0xd8, 75, 0x48];
        s64be.extend_from_slice(&(-1i64).to_be_bytes());
        assert_eq!(cbor_to_json(&s64be).unwrap(), json!([-1]));
        // sint16, little-endian: tag 77.
        let s16le = [0xd8, 77, 0x42, 0xfe, 0xff];
        assert_eq!(cbor_to_json(&s16le).unwrap(), json!([-2]));
        // float32, little-endian: tag 85.
        let mut f32le = vec![0xd8, 85, 0x44];
        f32le.extend_from_slice(&0.5f32.to_le_bytes());
        assert_eq!(cbor_to_json(&f32le).unwrap(), json!([0.5]));
        // float64, big-endian: tag 82.
        let mut f64be = vec![0xd8, 82, 0x48];
        f64be.extend_from_slice(&(-2.25f64).to_be_bytes());
        assert_eq!(cbor_to_json(&f64be).unwrap(), json!([-2.25]));
        // Bytes that do not divide into the elements, and 128-bit floats.
        assert!(cbor_to_json(&[0xd8, 70, 0x43, 1, 2, 3]).is_err());
        assert!(cbor_to_json(&[0xd8, 83, 0x40]).is_ok_and(|v| v == json!([])));
        let mut f128 = vec![0xd8, 83, 0x50];
        f128.extend_from_slice(&[0; 16]);
        assert!(cbor_to_json(&f128).is_err());
    }
}

#[cfg(test)]
mod nan_score_tests {
    use super::*;

    fn zset(scores: &[(&str, f64)]) -> KiviDBValue {
        let mut ss = SortedSetInner::new();
        for (member, score) in scores {
            ss.insert(Arc::from(member.as_bytes()), *score);
        }
        KiviDBValue::SortedSet(Arc::new(parking_lot::RwLock::new(ss)))
    }

    fn image(key: &str, value: &KiviDBValue) -> Vec<u8> {
        let mut out = Vec::new();
        write_kdb_header(&mut out, 1).unwrap();
        write_kdb_entry(&mut out, key, value.view()).unwrap();
        write_kdb_db_end(&mut out).unwrap();
        out
    }

    /// `data` sealed as Redis seals a `DUMP` payload, from RDB version 11.
    fn redis_payload(data: &[u8]) -> Vec<u8> {
        let mut out = data.to_vec();
        out.extend_from_slice(&11u16.to_le_bytes());
        let crc = redis_crc64(&out);
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }

    /// A snapshot holding a NaN score does not load, and says which key
    /// holds it, as Redis refuses its own (#414). Nor does it pass as a
    /// full-sync payload. Infinite scores load.
    #[test]
    fn a_snapshot_with_a_nan_score_does_not_load() {
        let bad = image("scores", &zset(&[("a", 1.0), ("b", f64::NAN)]));
        let Err(e) = load_snapshot_from(&bad[..]) else {
            panic!("a NaN score loaded");
        };
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        assert_eq!(
            e.to_string(),
            "Zset with NAN score detected in key 'scores'"
        );
        assert!(verify_snapshot(&bad[..]).is_err());

        let good = image(
            "scores",
            &zset(&[("a", f64::NEG_INFINITY), ("b", f64::INFINITY), ("c", -0.0)]),
        );
        let loaded = load_snapshot_from(&good[..]).expect("infinite scores load");
        match loaded.dbs[0].get(&b"scores"[..]) {
            Some(KiviDBValue::SortedSet(ss)) => assert_eq!(ss.read().len(), 3),
            _ => panic!("the sorted set is not there"),
        }
        assert_eq!(verify_snapshot(&good[..]).unwrap(), 1);
    }

    /// `RESTORE` of a payload with a NaN score is `ERR Bad data format`, in
    /// KiviDB's form and in Redis's (`ZSET`, `ZSET_2`), as in Redis.
    #[test]
    fn a_dump_payload_with_a_nan_score_is_bad_data() {
        let nan = dump_payload(&zset(&[("a", 1.0), ("b", f64::NAN)])).unwrap();
        assert_eq!(
            restore_payload_checked(&nan).err(),
            Some(RestoreError::BadData)
        );
        let inf = dump_payload(&zset(&[("a", f64::INFINITY), ("b", f64::NEG_INFINITY)])).unwrap();
        match restore_payload_checked(&inf) {
            Ok(KiviDBValue::SortedSet(ss)) => assert_eq!(ss.read().len(), 2),
            _ => panic!("infinite scores restore"),
        }

        // RDB_TYPE_ZSET_2: one member, `m`, and its score as a binary double.
        let zset_2 = |score: f64| {
            let mut data = vec![5u8, 1, 1, b'm'];
            data.extend_from_slice(&score.to_le_bytes());
            redis_payload(&data)
        };
        assert!(restore_payload_checked(&zset_2(1.5)).is_ok());
        assert!(restore_payload_checked(&zset_2(f64::INFINITY)).is_ok());
        assert_eq!(
            restore_payload_checked(&zset_2(f64::NAN)).err(),
            Some(RestoreError::BadData)
        );
        // RDB_TYPE_ZSET: the score as text, 253 standing for NaN and 254 for
        // +inf.
        assert!(restore_payload_checked(&redis_payload(&[3, 1, 1, b'm', 254])).is_ok());
        assert!(
            restore_payload_checked(&redis_payload(&[3, 1, 1, b'm', 3, b'1', b'.', b'5'])).is_ok()
        );
        assert_eq!(
            restore_payload_checked(&redis_payload(&[3, 1, 1, b'm', 253])).err(),
            Some(RestoreError::BadData)
        );
    }
}

/// The empty key in an image (#441).
#[cfg(test)]
mod empty_key_tests {
    use super::*;

    fn string(v: &str) -> KiviDBValue {
        KiviDBValue::String(SharedBytes::from(v.as_bytes()))
    }

    fn image(maps: &[HashMap<String, KiviDBValue>]) -> Vec<u8> {
        let mut out = Vec::new();
        write_kdb_image(&mut out, maps, None).unwrap();
        out
    }

    fn get_string(map: &HashMap<Key, KiviDBValue>, key: &str) -> Vec<u8> {
        match map.get(key.as_bytes()) {
            Some(KiviDBValue::String(bytes)) => bytes.as_ref().to_vec(),
            _ => panic!("{key:?} is not a string"),
        }
    }

    /// It was written with the length that ends a database: the rest of
    /// that database, and every database after it, could not be read.
    #[test]
    fn the_empty_key_is_read_back_in_every_database() {
        let db0 = HashMap::from([(String::new(), string("x")), ("a".to_string(), string("1"))]);
        let db1 = HashMap::from([("b".to_string(), string("2")), (String::new(), string("y"))]);
        let whole = image(&[db0, db1]);
        assert_eq!(verify_snapshot(whole.as_slice()).unwrap(), 4);
        let loaded = load_snapshot_from(whole.as_slice()).unwrap();
        assert_eq!(get_string(&loaded.dbs[0], ""), b"x");
        assert_eq!(get_string(&loaded.dbs[0], "a"), b"1");
        assert_eq!(get_string(&loaded.dbs[1], ""), b"y");
        assert_eq!(get_string(&loaded.dbs[1], "b"), b"2");
    }

    /// The empty key is the stand-in length and no bytes; any other key, an
    /// empty value and empty members are written as they always were.
    #[test]
    fn only_the_empty_key_is_written_differently() {
        let mut entry = Vec::new();
        write_kdb_entry(&mut entry, "", string("x").view()).unwrap();
        let mut expected = u32::MAX.to_le_bytes().to_vec();
        expected.push(TAG_STRING);
        expected.extend(1u32.to_le_bytes());
        expected.push(b'x');
        assert_eq!(entry, expected);

        let mut entry = Vec::new();
        write_kdb_entry(&mut entry, "k", string("").view()).unwrap();
        let mut expected = 1u32.to_le_bytes().to_vec();
        expected.push(b'k');
        expected.push(TAG_STRING);
        expected.extend(0u32.to_le_bytes());
        assert_eq!(entry, expected);
    }

    /// A `DUMP` payload that names a field twice restores it once, in its
    /// first place with its last value, in a block and in a table.
    #[test]
    fn a_payload_naming_a_field_twice_keeps_its_first_place_and_last_value() {
        for n in [3usize, 600] {
            let mut payload = vec![TAG_HASH];
            payload.extend(((n + 1) as u32).to_le_bytes());
            let mut put = |bytes: &[u8]| {
                payload.extend((bytes.len() as u32).to_le_bytes());
                payload.extend_from_slice(bytes);
            };
            for i in 0..n {
                put(format!("f{i}").as_bytes());
                put(format!("v{i}").as_bytes());
            }
            put(b"f1");
            put(b"again");
            let Some(KiviDBValue::Hash(hash)) = deserialize_value(&payload) else {
                panic!("not a hash");
            };
            let hash = hash.read();
            assert_eq!(hash.is_table(), n > 512);
            assert_eq!(hash.len(), n);
            assert_eq!(hash.get_bytes("f1"), Some(&b"again"[..]));
            if !hash.is_table() {
                // A block keeps the field where it was first set.
                assert_eq!(hash.keys().nth(1), Some(&b"f1"[..]));
            }
        }
    }

    /// An empty hash field, set member, sorted set member and list element
    /// have a count before them, not a marker after them: they were never
    /// read as an end. Under the empty key, too.
    #[test]
    fn empty_fields_and_members_round_trip() {
        let mut fields = crate::types::HashFields::default();
        fields.insert_bytes("", b"v");
        fields.insert_bytes("f", b"");
        let mut members = crate::member_set::MemberSet::new();
        members.insert(Arc::from(&b""[..]));
        members.insert(Arc::from(&b"m"[..]));
        let mut zset = SortedSetInner::new();
        zset.insert(Arc::from(&b""[..]), 1.5);
        zset.insert(Arc::from(&b"z"[..]), 2.0);
        let db0 = HashMap::from([
            (
                String::new(),
                KiviDBValue::Hash(Arc::new(parking_lot::RwLock::new(fields))),
            ),
            (
                "set".to_string(),
                KiviDBValue::Set(Arc::new(parking_lot::RwLock::new(members))),
            ),
            (
                "zset".to_string(),
                KiviDBValue::SortedSet(Arc::new(parking_lot::RwLock::new(zset))),
            ),
            (
                "list".to_string(),
                KiviDBValue::List(Arc::new(parking_lot::RwLock::new(
                    [&b""[..], &b"e"[..]].into_iter().collect(),
                ))),
            ),
        ]);
        let whole = image(&[db0, HashMap::from([("after".to_string(), string("1"))])]);
        assert_eq!(verify_snapshot(whole.as_slice()).unwrap(), 5);
        let loaded = load_snapshot_from(whole.as_slice()).unwrap();
        match loaded.dbs[0].get(&b""[..]) {
            Some(KiviDBValue::Hash(hash)) => {
                let hash = hash.read();
                assert_eq!(hash.len(), 2);
                assert_eq!(hash.get_bytes(""), Some(&b"v"[..]));
                assert_eq!(hash.get_bytes("f"), Some(&b""[..]));
            }
            _ => panic!("the empty key is not a hash"),
        }
        match loaded.dbs[0].get(&b"set"[..]) {
            Some(KiviDBValue::Set(set)) => {
                let set = set.read();
                assert_eq!(set.len(), 2);
                assert!(set.iter().any(|m| m.is_empty()));
            }
            _ => panic!("set is not a set"),
        }
        match loaded.dbs[0].get(&b"zset"[..]) {
            Some(KiviDBValue::SortedSet(zset)) => {
                let zset = zset.read();
                assert_eq!(zset.len(), 2);
                assert!(zset.iter().any(|(m, score)| m.is_empty() && score == 1.5));
            }
            _ => panic!("zset is not a sorted set"),
        }
        match loaded.dbs[0].get(&b"list"[..]) {
            Some(KiviDBValue::List(list)) => {
                let list = list.read();
                assert_eq!(list.len(), 2);
                assert!(list.get(0).is_some_and(|e| e.is_empty()));
            }
            _ => panic!("list is not a list"),
        }
        assert_eq!(get_string(&loaded.dbs[1], "after"), b"1");
    }

    /// A reader before 1.2.1 reads the stand-in as the length of a key and
    /// asks for that many bytes (`read_exactly`, as 1.2.0 has it): the image
    /// runs out first, and the load fails, with nothing taken for a key.
    #[test]
    fn a_reader_before_the_marker_runs_out_of_image_at_it() {
        let whole = image(&[HashMap::from([(String::new(), string("x"))])]);
        let at = KDB_MAGIC.len() + 4;
        assert_eq!(&whole[at..at + 4], &u32::MAX.to_le_bytes());
        let mut rest = &whole[at + 4..];
        let err = read_exactly(&mut rest, u32::MAX as usize).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    /// An image as 1.2.0 wrote it: the empty key with the length that ends a
    /// database, then its value. Each database's entries in the order given.
    fn image_1_2_0(dbs: &[Vec<(&str, KiviDBValue)>], expiries: &[HashMap<String, u64>]) -> Vec<u8> {
        let mut out = Vec::new();
        write_kdb_header(&mut out, dbs.len() as u32).unwrap();
        for db in dbs {
            for (key, value) in db {
                if key.is_empty() {
                    out.extend(0u32.to_le_bytes());
                    write_kdb_value(&mut out, value.view()).unwrap();
                } else {
                    write_kdb_entry(&mut out, key, value.view()).unwrap();
                }
            }
            write_kdb_db_end(&mut out).unwrap();
        }
        write_kdb_expiry_maps(&mut out, expiries).unwrap();
        write_kdb_functions_section(&mut out, Some(b"libraries")).unwrap();
        out
    }

    fn hash(field: &str, value: &str) -> KiviDBValue {
        let mut fields = crate::types::HashFields::default();
        fields.insert_bytes(field, value.as_bytes());
        KiviDBValue::Hash(Arc::new(parking_lot::RwLock::new(fields)))
    }

    /// What the server writes (a capture of the keyspace, for `SAVE`, the
    /// AOF's checkpoint and a full sync) has the empty key under the
    /// stand-in, both a string's (written apart from the other values) and
    /// another value's. The reader also takes 1.2.0's layout, so a load alone
    /// would not tell whether the writer went back to it.
    #[test]
    fn a_capture_writes_the_empty_key_under_the_stand_in() {
        let far = unix_ms_now() + 3_600_000;
        let store = crate::store::new_store(2);
        restore_into_store(
            vec![
                HashMap::from([(Key::default(), string("x"))]),
                HashMap::from([(Key::default(), hash("f", "v"))]),
            ],
            &store,
        );
        restore_expiries_into_store(
            vec![
                HashMap::from([(Key::default(), far)]),
                HashMap::from([(Key::default(), far + 1)]),
            ],
            &store,
        );
        let image = freeze_dataset_for_disk(&store, None)
            .unwrap()
            .into_payload()
            .unwrap();
        // The header, then database 0's one entry: the stand-in and no key
        // bytes, a string of one byte, the database's end.
        let header = KDB_MAGIC.len() + 4;
        assert_eq!(&image[header..header + 4], &u32::MAX.to_le_bytes());
        assert_eq!(image[header + 4], TAG_STRING);
        let db1 = header + 4 + 1 + 4 + 1 + 4;
        assert_eq!(&image[db1 - 4..db1], &0u32.to_le_bytes());
        assert_eq!(&image[db1..db1 + 4], &u32::MAX.to_le_bytes());
        assert_eq!(image[db1 + 4], TAG_HASH);

        let loaded = load_snapshot_from(image.as_slice()).unwrap();
        assert_eq!(get_string(&loaded.dbs[0], ""), b"x");
        assert!(matches!(
            loaded.dbs[1].get(&b""[..]),
            Some(KiviDBValue::Hash(_))
        ));
        assert_eq!(loaded.expiries[0].get(&b""[..]), Some(&far));
        assert_eq!(loaded.expiries[1].get(&b""[..]), Some(&(far + 1)));
    }

    /// In the last database (with `databases 1`, the only one) a 1.2.0 empty
    /// key was read as the database's end, and its tag as the start of a
    /// section that was not one: the image loaded without the rest of the
    /// database, the times to live and the function libraries.
    #[test]
    fn a_1_2_0_image_with_the_empty_key_in_its_last_database_loads_whole() {
        let far = unix_ms_now() + 3_600_000;
        let db = vec![("a", string("1")), ("", hash("f", "v")), ("b", string("2"))];
        let exp = vec![HashMap::from([
            ("a".to_string(), far),
            (String::new(), far + 1),
            ("b".to_string(), far + 2),
        ])];
        let old = image_1_2_0(&[db], &exp);
        assert_eq!(verify_snapshot(&old).unwrap(), 3);
        // Read once, as the AOF's and a full sync's readers did: the last
        // database needs no second reading.
        for loaded in [
            load_snapshot_from(old.as_slice()).unwrap(),
            load_snapshot_bytes(&old).unwrap(),
        ] {
            assert_eq!(loaded.dbs[0].len(), 3);
            assert_eq!(get_string(&loaded.dbs[0], "a"), b"1");
            assert_eq!(get_string(&loaded.dbs[0], "b"), b"2");
            assert!(matches!(
                loaded.dbs[0].get(&b""[..]),
                Some(KiviDBValue::Hash(_))
            ));
            assert_eq!(loaded.expiries[0].get(&b"a"[..]), Some(&far));
            assert_eq!(loaded.expiries[0].get(&b""[..]), Some(&(far + 1)));
            assert_eq!(loaded.expiries[0].get(&b"b"[..]), Some(&(far + 2)));
            assert_eq!(loaded.functions.as_deref(), Some(&b"libraries"[..]));
        }
    }

    /// Before the last database, the byte after a 1.2.0 empty key's 0 could
    /// as well begin the next database: such an image is read again with
    /// the empty key there. Here in the first database (as `SET "" x` with
    /// the default 16 databases) and the last, with a database between whose
    /// first key is one byte long, so its length's first byte is a tag too.
    #[test]
    fn a_1_2_0_image_with_the_empty_key_before_its_last_database_loads_whole() {
        let far = unix_ms_now() + 3_600_000;
        let dbs = vec![
            vec![("x", string("1")), ("", string("e0"))],
            vec![("k", string("v"))],
            vec![("", string("e2")), ("z", string("9"))],
        ];
        let exp = vec![
            HashMap::from([(String::new(), far)]),
            HashMap::new(),
            HashMap::from([("z".to_string(), far + 1)]),
        ];
        let old = image_1_2_0(&dbs, &exp);
        assert!(load_snapshot_from(old.as_slice()).is_err());
        assert_eq!(verify_snapshot(&old).unwrap(), 5);
        let loaded = load_snapshot_bytes(&old).unwrap();
        assert_eq!(get_string(&loaded.dbs[0], ""), b"e0");
        assert_eq!(get_string(&loaded.dbs[0], "x"), b"1");
        assert_eq!(get_string(&loaded.dbs[1], "k"), b"v");
        assert_eq!(get_string(&loaded.dbs[2], ""), b"e2");
        assert_eq!(get_string(&loaded.dbs[2], "z"), b"9");
        assert_eq!(loaded.expiries[0].get(&b""[..]), Some(&far));
        assert_eq!(loaded.expiries[2].get(&b"z"[..]), Some(&(far + 1)));
        assert_eq!(loaded.functions.as_deref(), Some(&b"libraries"[..]));

        // From a file, as at startup.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dump.kdb");
        std::fs::write(&path, &old).unwrap();
        let loaded = load_snapshot(path.to_str().unwrap()).unwrap();
        assert_eq!(get_string(&loaded.dbs[0], ""), b"e0");
        assert_eq!(get_string(&loaded.dbs[2], ""), b"e2");
    }

    /// A 1.2.0 image, read with `databases 1`: the empty key in database 0,
    /// before the last, and database 1 empty. The first reading takes the
    /// empty key's 0 for database 0's end, and what follows realigns as a
    /// key in database 1 (`"\0"`, from the empty string's length and the
    /// next key's length and byte) before it fails. That key used to refuse
    /// the image at once, and the right reading was never tried (#482).
    #[test]
    fn a_wrong_reading_of_a_1_2_0_image_past_the_databases_is_not_the_refusal() {
        let old = image_1_2_0(&[vec![("", string("")), ("\0", string("v"))], vec![]], &[]);
        // The first reading alone: past database 0, then a failure on what
        // it misread, not the refusal.
        let first = read_image(old.as_slice(), true, &[], &mut Vec::new(), 1)
            .err()
            .expect("the first reading loaded");
        assert!(!is_past_databases(&first), "{first}");
        let (loaded, _, _) = read_retrying(|| Ok(old.as_slice()), true, 1).unwrap();
        assert_eq!(get_string(&loaded.dbs[0], ""), b"");
        assert_eq!(get_string(&loaded.dbs[0], "\0"), b"v");
        assert!(loaded.dbs[1].is_empty());
    }

    /// A 1.2.0 image whose right reading is the second, with a key in a
    /// database past the server's: refused for that, not with the first
    /// reading's error.
    #[test]
    fn a_later_reading_refused_for_its_databases_says_so() {
        let old = image_1_2_0(
            &[
                vec![("x", string("1")), ("", string("e0"))],
                vec![("k", string("v"))],
            ],
            &[],
        );
        assert!(read_retrying(|| Ok(old.as_slice()), true, 2).is_ok());
        let err = read_retrying(|| Ok(old.as_slice()), true, 1)
            .err()
            .expect("loaded into one database");
        assert!(is_past_databases(&err), "{err}");
        assert!(err.to_string().contains("keys in database 1"), "{err}");
        let err = read_retrying(|| Ok(old.as_slice()), false, 1)
            .err()
            .expect("verified for one database");
        assert!(is_past_databases(&err), "{err}");
    }

    /// An image of 32 databases with keys in database 0 alone loads into 16,
    /// as every `dump.kdb` of a server with `databases 32` does; one with a
    /// key in database 20, or an index there, is refused, naming it.
    #[test]
    fn only_keys_or_an_index_past_the_databases_refuse_an_image() {
        let mut dbs: Vec<HashMap<String, KiviDBValue>> = (0..32).map(|_| HashMap::new()).collect();
        dbs[0].insert("a".into(), string("1"));
        let mut out = Vec::new();
        write_kdb_image(&mut out, &dbs, None).unwrap();
        let (loaded, keys, _) = read_retrying(|| Ok(out.as_slice()), true, 16).unwrap();
        assert_eq!((keys, get_string(&loaded.dbs[0], "a")), (1, b"1".to_vec()));

        dbs[20].insert("b".into(), string("2"));
        let mut out = Vec::new();
        write_kdb_image(&mut out, &dbs, None).unwrap();
        let err = read_retrying(|| Ok(out.as_slice()), true, 16)
            .err()
            .unwrap();
        assert!(err.to_string().contains("keys in database 20"), "{err}");
        assert!(err.to_string().contains("databases 21"), "{err}");
        assert!(read_retrying(|| Ok(out.as_slice()), true, 21).is_ok());

        dbs[20].clear();
        let schema = crate::vector::IndexSchema {
            name: "idx20".into(),
            db_index: 20,
            on: crate::vector::IndexOn::Hash,
            prefixes: vec!["p:".into()],
            fields: Vec::new(),
            aliases: Vec::new(),
            stopwords: None,
            synonyms: Default::default(),
            language: Default::default(),
            default_score: 1.0,
            score_field: None,
            nofreqs: false,
            filter: None,
        };
        let store = crate::vector::new_index_store();
        store.write().insert("idx20".into(), schema.into_def());
        let mut out = Vec::new();
        write_kdb_image(&mut out, &dbs, Some(&store)).unwrap();
        let err = read_retrying(|| Ok(out.as_slice()), true, 16)
            .err()
            .unwrap();
        assert!(is_past_databases(&err), "{err}");
        assert!(
            err.to_string().contains("the index idx20 in database 20"),
            "{err}"
        );
        let (loaded, _, _) = read_retrying(|| Ok(out.as_slice()), true, 32).unwrap();
        assert_eq!(loaded.index_schemas[0].db_index, 20);
    }

    /// `image` opened by `load_snapshot_with`, counting the openings.
    fn readings(image: &[u8]) -> (io::Result<LoadedSnapshot>, usize) {
        let mut opened = 0;
        let loaded = load_snapshot_with(|| {
            opened += 1;
            Ok(image)
        })
        .map(|(loaded, _)| loaded);
        (loaded, opened)
    }

    /// `dbs` databases each holding `key`, then a value of no known type: an
    /// image that no reading loads.
    fn damaged(dbs: u32, key: &str) -> Vec<u8> {
        let mut out = Vec::new();
        write_kdb_header(&mut out, dbs).unwrap();
        for _ in 0..dbs {
            write_kdb_entry(&mut out, key, string("v").view()).unwrap();
            write_kdb_db_end(&mut out).unwrap();
        }
        out.truncate(out.len() - 4 - 1 - 4 - 1);
        out.push(0xEE);
        out
    }

    /// An end is read again as the empty key only where the next database's
    /// first byte could be the empty key's tag.
    #[test]
    fn an_image_is_read_again_only_where_1_2_0_could_have_put_the_empty_key() {
        // Keys of 16 bytes or more: no database's first byte is a tag.
        let (loaded, opened) = readings(&damaged(16, "a-key-long-enough-for-that"));
        assert!(loaded.is_err());
        assert_eq!(opened, 1);
        // One-byte keys: every end could be one.
        let (loaded, opened) = readings(&damaged(16, "k"));
        assert!(loaded.is_err());
        assert!(
            (2..=readings_for(server_databases())).contains(&opened),
            "{opened} readings"
        );
        // However many databases, no more readings than are made, nor plans.
        let (loaded, opened) = readings(&damaged(100_000, "k"));
        assert!(loaded.is_err());
        assert!(
            opened <= readings_for(server_databases()),
            "{opened} readings"
        );
    }

    /// An image cut short inside a section is a fault of its layout, so it
    /// is read again where 1.2.0 could have put the empty key, no more than
    /// [`readings_for`] times, and refused with the first reading's error, which
    /// says where it is cut (#474).
    #[test]
    fn an_image_cut_inside_a_section_is_read_again_a_bounded_number_of_times() {
        for dbs in [16, 100_000] {
            let mut image = Vec::new();
            write_kdb_header(&mut image, dbs).unwrap();
            for _ in 0..dbs {
                // One-byte keys: every end could be 1.2.0's empty key.
                write_kdb_entry(&mut image, "k", string("v").view()).unwrap();
                write_kdb_db_end(&mut image).unwrap();
            }
            let whole_len = image.len();
            for (section, magic) in [
                ("index", KDB_INDEX_MAGIC),
                ("HNSW graph", KDB_HNSW_MAGIC),
                ("index alias", KDB_ALIAS_MAGIC),
                ("expiry", KDB_EXPIRY_MAGIC),
            ] {
                image.truncate(whole_len);
                image.extend_from_slice(magic);
                image.extend(1u32.to_le_bytes());
                image.extend(5u32.to_le_bytes());
                image.extend(b"ab");
                let (loaded, opened) = readings(&image);
                let err = loaded.err().unwrap_or_else(|| panic!("{section} loaded"));
                assert!(
                    (2..=readings_for(server_databases())).contains(&opened),
                    "{section}: {opened} readings"
                );
                assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof, "{section}");
                assert!(
                    err.to_string().contains(&format!("its {section} section")),
                    "{section}: {err}"
                );
                assert!(verify_snapshot(&image).is_err(), "{section}");
            }
        }
    }

    /// A reading the disk failed is not read again; nor is an image that
    /// cannot be opened again, which fails with what the first reading
    /// found.
    #[test]
    fn a_failure_of_the_disk_is_not_read_again() {
        struct Failing<'a>(&'a [u8]);
        impl Read for Failing<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if self.0.len() < 20 {
                    return Err(io::Error::other("the disk failed"));
                }
                self.0.read(buf)
            }
        }
        let image = damaged(16, "k");
        let mut opened = 0;
        let err = load_snapshot_with(|| {
            opened += 1;
            Ok(Failing(&image))
        })
        .err()
        .unwrap();
        assert_eq!(opened, 1);
        assert_eq!(err.to_string(), "the disk failed");

        let mut opened = 0;
        let err = load_snapshot_with(|| {
            opened += 1;
            if opened > 1 {
                return Err(io::Error::other("cannot open it again"));
            }
            Ok(image.as_slice())
        })
        .err()
        .unwrap();
        assert_eq!(opened, 2);
        assert_ne!(err.to_string(), "cannot open it again");
    }

    /// A reading that takes 1.2.0's empty key does not pass over a section
    /// it does not know: 1.2.0 wrote none.
    #[test]
    fn an_image_read_with_1_2_0s_empty_key_holds_no_section_1_2_0_did_not_know() {
        let before_last = vec![vec![("", string("x"))], vec![("k", string("v"))]];
        let last = vec![vec![("k", string("v")), ("", string("x"))]];
        for dbs in [before_last, last] {
            let old = image_1_2_0(&dbs, &[]);
            assert!(load_snapshot_bytes(&old).is_ok());
            let mut newer = old.clone();
            newer.extend_from_slice(b"KIVIZZ9\0and what it holds");
            assert!(load_snapshot_bytes(&newer).is_err());
            assert!(verify_snapshot(&newer).is_err());
            let mut damaged = old.clone();
            damaged.extend_from_slice(KDB_INDEX_MAGIC);
            damaged.extend_from_slice(&[0xFF; 16]);
            assert!(load_snapshot_bytes(&damaged).is_err());
        }
    }

    /// What follows the last database's end is the end of the image or a
    /// section. Anything else is refused, not passed over with the image
    /// taken for whole.
    #[test]
    fn bytes_after_the_last_database_that_are_not_a_section_are_refused() {
        let mut whole = Vec::new();
        write_kdb_header(&mut whole, 1).unwrap();
        write_kdb_entry(&mut whole, "a", string("1").view()).unwrap();
        write_kdb_db_end(&mut whole).unwrap();
        let tails: [&[u8]; 6] = [
            b"garbage!",
            b"garbage, more of it",
            b"gar",
            b"KIVI",
            &[1, 0xFF, 0xFF, 0xFF, 0x7F],
            &[3, 9],
        ];
        for tail in tails {
            let mut bad = whole.clone();
            bad.extend_from_slice(tail);
            assert!(load_snapshot_bytes(&bad).is_err(), "{tail:?} loaded");
            assert!(
                load_snapshot_from(bad.as_slice()).is_err(),
                "{tail:?} loaded"
            );
            assert!(verify_snapshot(&bad).is_err(), "{tail:?} verified");
        }
        // A section this build does not know is still passed over.
        let mut newer = whole.clone();
        newer.extend_from_slice(b"KIVIZZ9\0and what it holds");
        assert_eq!(load_snapshot_bytes(&newer).unwrap().dbs[0].len(), 1);
    }

    /// Lengths that are not the stand-in are read as lengths still: one that
    /// says more than the image holds, or the stand-in with the image cut
    /// after it or a value of no type after it, is refused.
    #[test]
    fn a_garbage_or_truncated_key_length_is_still_refused() {
        let mut header = Vec::new();
        write_kdb_header(&mut header, 1).unwrap();

        let mut long = header.clone();
        long.extend((u32::MAX - 1).to_le_bytes());
        long.extend(b"short");
        assert!(load_snapshot_from(long.as_slice()).is_err());
        assert!(verify_snapshot(long.as_slice()).is_err());

        let mut cut = header.clone();
        cut.extend(u32::MAX.to_le_bytes());
        assert!(load_snapshot_from(cut.as_slice()).is_err());
        assert!(verify_snapshot(cut.as_slice()).is_err());

        let mut untyped = cut.clone();
        untyped.push(0xEE);
        untyped.extend(0u32.to_le_bytes());
        assert!(load_snapshot_from(untyped.as_slice()).is_err());
        assert!(verify_snapshot(untyped.as_slice()).is_err());

        // Cut anywhere between the marker and the database's end.
        let whole = image(&[HashMap::from([(String::new(), string("x"))])]);
        let db_end = header.len() + 4 + 1 + 4 + 1 + 4;
        assert_eq!(&whole[db_end - 4..db_end], &0u32.to_le_bytes());
        for end in header.len() + 1..db_end {
            assert!(
                verify_snapshot(&whole[..end]).is_err(),
                "an image cut at {end} of {} verified",
                whole.len()
            );
        }
    }
}

/// An image that 1.2.0's empty key lets be read more than one way (#441).
#[cfg(test)]
pub(crate) mod readings_tests {
    use super::*;

    const ZERO: [u8; 4] = [0; 4];

    fn header(dbs: u32) -> Vec<u8> {
        let mut out = Vec::new();
        write_kdb_header(&mut out, dbs).unwrap();
        out
    }

    fn get_string(map: &HashMap<Key, KiviDBValue>, key: &[u8]) -> Vec<u8> {
        match map.get(key) {
            Some(KiviDBValue::String(bytes)) => bytes.as_ref().to_vec(),
            _ => panic!("{key:?} is not a string"),
        }
    }

    /// Three databases, of which the reading as 1.2.1 writes fails, and two
    /// readings with 1.2.0's empty key load, with different keys:
    ///
    /// - in database 0: the empty key, `"x"`; in database 1, `k`, a string
    ///   of 255 bytes;
    /// - in database 1: a key of 257 bytes, `""`, and the empty key, `""`.
    ///
    /// The second reading takes database 0's first 4 bytes for its end, and
    /// what the first reads as the empty key's value, database 0's end and
    /// `k` for the bytes of a key.
    pub(crate) fn two_ways() -> Vec<u8> {
        let mut out = header(3);
        // Database 0: its end, or the empty key: a string, of one byte.
        out.extend(ZERO);
        out.push(TAG_STRING);
        // Its length (1), or with the tag before it, the length of a key of
        // 257 bytes, which starts with the length's last byte.
        out.extend([1, 0, 0, 0]);
        let key_from = out.len() - 1;
        out.push(b'x');
        // Database 0's end, then `k` in database 1, a string of 255 bytes
        // that runs to database 1's end.
        out.extend(ZERO);
        out.extend(1u32.to_le_bytes());
        out.push(b'k');
        out.push(TAG_STRING);
        out.extend(255u32.to_le_bytes());
        let value_from = out.len();
        out.resize(key_from + 257, b'v');
        // The long key's value, `""`; then database 1's end, or the empty
        // key, `""`; then its end.
        out.push(TAG_STRING);
        out.extend(ZERO);
        out.extend(ZERO);
        out.push(TAG_STRING);
        out.extend(ZERO);
        assert_eq!(out.len() - value_from, 255);
        out.extend(ZERO);
        // Database 2, empty.
        out.extend(ZERO);
        out
    }

    /// Whether `err` refuses an image that reads more than one way, saying
    /// so; its text.
    fn refused(err: io::Error) -> String {
        assert!(reads_more_than_one_way(&err), "{err}");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData, "{err}");
        let text = err.to_string();
        assert!(text.contains("can be read more than one way"), "{text}");
        assert!(text.contains("database(s) [0]"), "{text}");
        assert!(text.contains("database(s) [1]"), "{text}");
        text
    }

    /// The image reads two ways, and loading it would load either: it is
    /// refused, saying so, wherever it is loaded or verified, before any
    /// reading that keeps what it reads.
    #[test]
    fn an_image_that_two_readings_load_differently_is_refused() {
        let image = two_ways();
        // The image as built: the reading as 1.2.1 writes fails, and both
        // readings with the empty key load it, differently.
        assert!(read_image(image.as_slice(), true, &[], &mut Vec::new(), 16).is_err());
        let (first, _) = read_image(image.as_slice(), true, &[0], &mut Vec::new(), 16).unwrap();
        assert_eq!(get_string(&first.dbs[0], b""), b"x");
        // `k` runs to database 1's end, which is followed by database 2's.
        let k_end = image.len() - 8;
        assert_eq!(get_string(&first.dbs[1], b"k"), &image[k_end - 255..k_end]);
        let (second, _) = read_image(image.as_slice(), true, &[1], &mut Vec::new(), 16).unwrap();
        assert!(second.dbs[0].is_empty());
        assert_eq!(second.dbs[1].len(), 2);
        assert_eq!(get_string(&second.dbs[1], b""), b"");

        refused(load_snapshot_bytes(&image).err().expect("loaded"));
        refused(verify_snapshot(&image).expect_err("verified"));
        // Three readings, none of which keeps anything: no dataset, whole
        // or in part, is made of an image that is refused.
        let mut opened = 0;
        refused(
            load_snapshot_with(|| {
                opened += 1;
                Ok(image.as_slice())
            })
            .err()
            .expect("loaded"),
        );
        assert_eq!(opened, 3);
        // As before: one reading, which fails.
        assert!(load_snapshot_from(image.as_slice()).is_err());
    }

    /// Loaded from a file, the refusal names it and says what to do; from a
    /// master, it says what to do about the master.
    #[test]
    fn the_refusal_names_the_file_and_what_to_do() {
        let image = two_ways();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dump.kdb");
        std::fs::write(&path, &image).unwrap();
        let path = path.to_str().unwrap();
        // At startup.
        let text = refused(crate::replication::load_dump(path).err().expect("loaded"));
        assert!(text.starts_with(path), "{text}");
        assert!(
            text.contains("restore the data from another copy"),
            "{text}"
        );
        // `preload-file` and an AOF's base.
        let text = refused(load_snapshot(path).err().expect("loaded"));
        assert!(text.starts_with(path), "{text}");
        // A full sync.
        let text = refused(refusal_of_payload(
            load_snapshot_bytes(&image).err().expect("loaded"),
        ));
        assert!(text.contains("upgrade the master"), "{text}");
        assert!(!text.contains("another copy"), "{text}");
    }

    /// A reading that loads is not taken for the only one if the others
    /// cannot all be made: the image cannot be opened again, or a reading
    /// fails on the disk.
    #[test]
    fn an_image_not_read_every_way_it_can_be_is_refused() {
        let image = two_ways();
        let mut opened = 0;
        let err = load_snapshot_with(|| {
            opened += 1;
            if opened > 2 {
                return Err(io::Error::other("cannot open it again"));
            }
            Ok(image.as_slice())
        })
        .err()
        .expect("loaded");
        assert!(reads_more_than_one_way(&err), "{err}");
        assert!(err.to_string().contains("cannot open it again"), "{err}");

        struct Failing<'a>(&'a [u8]);
        impl Read for Failing<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if self.0.len() < 20 {
                    return Err(io::Error::other("the disk failed"));
                }
                self.0.read(buf)
            }
        }
        let mut opened = 0;
        let err = load_snapshot_with(|| {
            opened += 1;
            Ok(if opened > 2 {
                Box::new(Failing(&image)) as Box<dyn Read + '_>
            } else {
                Box::new(image.as_slice())
            })
        })
        .err()
        .expect("loaded");
        assert!(reads_more_than_one_way(&err), "{err}");
        assert!(err.to_string().contains("the disk failed"), "{err}");
    }

    /// A 1.2.0 image of `dbs` databases: the empty key, `"e0"`, in database
    /// 0, and in each of the first `used`, `k<db>`, `v<db>`, whose length's
    /// first byte is a tag.
    fn image_1_2_0(dbs: u32, used: u32) -> Vec<u8> {
        let mut image = header(dbs);
        image.extend(ZERO);
        let e0 = KiviDBValue::String(SharedBytes::from(&b"e0"[..]));
        write_kdb_value(&mut image, e0.view()).unwrap();
        for db in 0..dbs {
            if db < used {
                let value = KiviDBValue::String(SharedBytes::from(format!("v{db}").as_bytes()));
                write_kdb_entry(&mut image, format!("k{db}").as_str(), value.view()).unwrap();
            }
            image.extend(ZERO);
        }
        image
    }

    fn check_1_2_0(loaded: &LoadedSnapshot, used: u32) {
        assert_eq!(get_string(&loaded.dbs[0], b""), b"e0");
        for db in 0..used {
            assert_eq!(
                get_string(&loaded.dbs[db as usize], format!("k{db}").as_bytes()),
                format!("v{db}").into_bytes()
            );
        }
    }

    /// Once the reading with the empty key in database 0 loads the image, it
    /// is read again with the ends of the databases after it taken for the
    /// empty key too. Those readings fail, and it loads, from the one more
    /// reading that keeps what it reads.
    #[test]
    fn a_1_2_0_image_whose_other_readings_fail_loads() {
        let image = image_1_2_0(4, 4);
        let mut opened = 0;
        let (loaded, _) = load_snapshot_with(|| {
            opened += 1;
            Ok(image.as_slice())
        })
        .unwrap();
        // As written, then with the empty key in database 0, and in 0 and 1,
        // and 0 and 2; then again, kept.
        assert_eq!(opened, 5);
        check_1_2_0(&loaded, 4);
        assert_eq!(verify_snapshot(&image).unwrap(), 5);
    }

    /// With `databases 64` and 40 of them holding keys, the reading that
    /// loads the image has 39 more to be made after it: more than the
    /// [`READINGS`] made of an image of 16. The readings made are as many
    /// as the databases call for, and the image loads.
    #[test]
    fn a_1_2_0_image_of_many_databases_loads() {
        let image = image_1_2_0(64, 40);
        let (loaded, keys, _) = read_retrying(|| Ok(image.as_slice()), true, 64).unwrap();
        assert_eq!(keys, 41);
        check_1_2_0(&loaded, 40);
        // With READINGS alone, they could not all be made: refused.
        let err = read_retrying_within(|| Ok(image.as_slice()), true, 64, READINGS)
            .err()
            .expect("loaded");
        assert!(reads_more_than_one_way(&err), "{err}");
    }

    /// An image whose readings run out once one loads it, with others still
    /// to be made, is refused, not loaded on that one; with room for them,
    /// it loads.
    #[test]
    fn an_image_whose_readings_run_out_is_refused() {
        let image = image_1_2_0(4, 4);
        let err = read_retrying_within(|| Ok(image.as_slice()), true, 16, 3)
            .err()
            .expect("loaded");
        assert!(reads_more_than_one_way(&err), "{err}");
        let text = err.to_string();
        assert!(text.contains("not every other reading"), "{text}");
        assert!(text.contains("more ways than the 3 readings"), "{text}");
        assert!(verify_snapshot(&image).is_ok());
        let (loaded, _, _, _) = read_retrying_within(|| Ok(image.as_slice()), true, 16, 5).unwrap();
        check_1_2_0(&loaded, 4);
    }

    /// A reading that would load the image but for a key in a database past
    /// the server's (#482) is a reading that loads it: with another that
    /// loads it, the image reads more than one way.
    #[test]
    fn a_reading_refused_for_its_databases_still_loads_the_image() {
        let image = two_ways();
        // Reading [1] has keys in database 1.
        let err = read_retrying(|| Ok(image.as_slice()), true, 1)
            .err()
            .expect("loaded");
        refused(err);
    }

    /// The readings that are to be made but there is no room for are noted,
    /// so that a reading that loads is not taken for the only one.
    #[test]
    fn readings_left_out_are_noted() {
        let mut plans = Vec::new();
        assert!(push_plans(&mut plans, &[], &[0, 2], 2));
        assert_eq!(plans, vec![vec![2], vec![0]]);
        let mut plans = Vec::new();
        assert!(!push_plans(&mut plans, &[], &[0, 2, 3], 2));
        assert_eq!(plans, vec![vec![2], vec![0]]);
        let mut plans = Vec::new();
        assert!(push_plans(&mut plans, &[2], &[0, 2, 3], 1));
        assert_eq!(plans, vec![vec![2, 3]]);
        let ends: Vec<usize> = (0..MAX_READINGS).collect();
        assert!(!push_plans(&mut Vec::new(), &[], &ends, MAX_READINGS));
        assert_eq!(readings_for(16), 64);
        assert_eq!(readings_for(usize::MAX), MAX_READINGS);
    }

    /// Passing over a value refuses what reading it refuses: a hash field
    /// that is not UTF-8, cut anywhere in a character or not; a sorted set
    /// score that is not a number; a value cut short.
    #[test]
    fn passing_over_a_value_refuses_what_reading_it_does() {
        let field = |bytes: &[u8]| {
            let mut out = Vec::new();
            write_bytes(&mut out, bytes).unwrap();
            out
        };
        let mut long = "€".repeat(5000).into_bytes();
        assert!(skip_text(&mut field(&long).as_slice()).unwrap());
        long.push(0xC3);
        assert!(!skip_text(&mut field(&long).as_slice()).unwrap());
        long.pop();
        long[4097] = 0xFF;
        assert!(!skip_text(&mut field(&long).as_slice()).unwrap());

        let mut hash = 1u32.to_le_bytes().to_vec();
        hash.extend(field(&[0xFF]));
        hash.extend(field(b"v"));
        assert!(skip_value(&mut hash.as_slice(), TAG_HASH).is_err());
        let mut zset = 1u32.to_le_bytes().to_vec();
        zset.extend(field(b"m"));
        zset.extend(f64::NAN.to_le_bytes());
        assert!(skip_value(&mut zset.as_slice(), TAG_SORTEDSET).is_err());
        let cut = field(b"value");
        assert!(skip_value(&mut &cut[..cut.len() - 1], TAG_STRING).is_err());
    }

    /// An image as 1.2.1 writes it, the empty key in every database and
    /// first keys whose length begins with a tag, is read once, as before.
    #[test]
    fn an_image_as_1_2_1_writes_it_is_read_once() {
        let string = |v: &str| KiviDBValue::String(SharedBytes::from(v.as_bytes()));
        let dbs: Vec<HashMap<String, KiviDBValue>> = (0..16)
            .map(|db| {
                HashMap::from([
                    (String::new(), string(&format!("e{db}"))),
                    ("k".to_string(), string("v")),
                ])
            })
            .collect();
        let mut image = Vec::new();
        write_kdb_image(&mut image, &dbs, None).unwrap();
        let mut opened = 0;
        let (loaded, _) = load_snapshot_with(|| {
            opened += 1;
            Ok(image.as_slice())
        })
        .unwrap();
        assert_eq!(opened, 1);
        for (db, map) in loaded.dbs.iter().enumerate() {
            assert_eq!(get_string(map, b""), format!("e{db}").into_bytes());
            assert_eq!(get_string(map, b"k"), b"v");
        }
        assert_eq!(verify_snapshot(&image).unwrap(), 32);
        assert_eq!(load_snapshot_bytes(&image).unwrap().dbs.len(), 16);
    }
}

/// A capture for `dump.kdb` that spills (#825): the image is the one laid
/// out in memory, byte for byte, whatever was spilled, held or read back.
#[cfg(test)]
mod spill_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn string(v: &str) -> KiviDBValue {
        KiviDBValue::String(SharedBytes::from(v.as_bytes()))
    }

    fn hash(field: &str, value: &str) -> KiviDBValue {
        let mut fields = crate::types::HashFields::default();
        fields.insert_bytes(field, value.as_bytes());
        KiviDBValue::Hash(Arc::new(parking_lot::RwLock::new(fields)))
    }

    /// Database 0: 120,000 hashes (so that several capture threads lay it
    /// out), some with a time to live, strings, and lists with one element
    /// larger than several parts between them. Database 1: one large hash.
    /// Database 2: strings only.
    fn dataset() -> crate::store::Store {
        let far = unix_ms_now() + 3_600_000;
        let store = crate::store::new_store(3);
        let mut db0: HashMap<Key, KiviDBValue> = HashMap::new();
        let mut timed: HashMap<Key, u64> = HashMap::new();
        let large = vec![b'l'; 200 << 10];
        for i in 0..120_000u64 {
            let key = Key::from(format!("h:{i}").as_bytes());
            db0.insert(key.clone(), hash(&format!("f{i}"), &"v".repeat(40)));
            if i % 7 == 0 {
                timed.insert(key, far + i);
            }
            if i % 30_000 == 0 {
                let list: ListValues = [&b"a"[..], large.as_slice(), &b"z"[..]]
                    .into_iter()
                    .collect();
                db0.insert(
                    Key::from(format!("l:{i}").as_bytes()),
                    KiviDBValue::List(Arc::new(parking_lot::RwLock::new(list))),
                );
            }
        }
        for i in 0..1_000u64 {
            db0.insert(Key::from(format!("s:{i}").as_bytes()), string("x"));
        }
        let mut big = crate::types::HashFields::default();
        for i in 0..20_000u64 {
            big.insert_bytes(&format!("field:{i}"), "w".repeat(20).as_bytes());
        }
        let db1 = HashMap::from([(
            Key::from(&b"big"[..]),
            KiviDBValue::Hash(Arc::new(parking_lot::RwLock::new(big))),
        )]);
        let db2: HashMap<Key, KiviDBValue> = (0..100u64)
            .map(|i| (Key::from(format!("t:{i}").as_bytes()), string("y")))
            .collect();
        restore_into_store(vec![db0, db1, db2], &store);
        restore_expiries_into_store(vec![timed, HashMap::new(), HashMap::new()], &store);
        store
    }

    /// Parts of 16 KiB, two queued at most; a full part waits for room
    /// (`waits`), so that what is spilled does not depend on the disk.
    fn spill(dir: &std::path::Path) -> Spill {
        Spill {
            dir: dir.to_path_buf(),
            part: 16 << 10,
            queue: 2,
            named: false,
            waits: true,
            stalled: None,
        }
    }

    /// The image laid out with no spill.
    fn kept(store: &crate::store::Store) -> Vec<u8> {
        freeze(
            &mut on_disk::Turn::default(),
            store,
            None,
            true,
            None,
            false,
        )
        .unwrap()
        .into_payload()
        .unwrap()
    }

    /// Keep the store unchanged across both captures. Comparing the whole
    /// image also checks ordering, expiries and the sections after the keys.
    fn assert_same_capture(store: &store::Store, spill: &Spill, threads: usize) -> usize {
        let capture =
            |n| freeze_with_threads(store, None, true, Some(spill), n, (true, false)).unwrap();
        let serial = capture(1);
        let expected = serial.into_payload().unwrap();
        let parallel = capture(threads);
        let used = parallel.worker_times.len();
        let actual = parallel.into_payload().unwrap();
        assert_eq!(actual.len(), expected.len());
        if let Some(at) = expected.iter().zip(&actual).position(|(a, b)| a != b) {
            panic!("capture differs at byte {at} with {threads} workers");
        }
        used
    }

    #[test]
    fn a_peer_cancelling_first_does_not_hide_the_capture_error() {
        let failed = AtomicBool::new(false);
        let error = std::thread::scope(|scope| {
            let cancelled =
                scope.spawn_released(|| Err::<(), _>(io::ErrorKind::Interrupted.into()));
            let original = scope.spawn_released(|| Err(io::ErrorKind::PermissionDenied.into()));
            join_capture_workers(vec![cancelled, original], &failed)
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert!(failed.load(Ordering::Relaxed));
    }

    #[test]
    fn taking_a_suffix_finishes_exactly_one_scan_per_worker() {
        let dir = tempfile::tempdir().unwrap();
        let config = spill(dir.path());
        let store = store::new_store(1);
        let shards: Vec<_> = store[0].iter().collect();
        let mid = shards.len() / 2;
        let failed = AtomicBool::new(false);
        for first in 0..2 {
            let ranges = ShardShare::new(mid, shards.len());
            let scanning = std::sync::atomic::AtomicUsize::new(2);
            for slot in [first, 1 - first] {
                let mut stream = SpillStream::default();
                let run = if slot == 0 {
                    &shards[..mid]
                } else {
                    &shards[mid..]
                };
                let (_, suffix) = capture_slot(
                    false,
                    run,
                    Some((&config, slot, &mut stream)),
                    &failed,
                    Some((&scanning, 2)),
                    Some((&ranges, &shards)),
                )
                .unwrap();
                assert_eq!(suffix.is_some(), slot == first);
                assert_eq!(scanning.load(Ordering::Relaxed), usize::from(slot == first));
            }
        }
    }

    #[test]
    fn a_suffix_never_overlaps_a_claimed_shard_in_either_direction() {
        for idle in 0..2 {
            let owner = 1 - idle;
            for claimed in 0..=8 {
                let share = ShardShare::new(8, 16);
                let mut done = share.0[idle].lock();
                done.start = done.end;
                drop(done);
                let start = owner * 8;
                let mut visited = Vec::new();
                for _ in 0..claimed {
                    visited.push(share.0[owner].lock().next().unwrap());
                }
                let tail = share.take_suffix(idle);
                assert_eq!(tail.len(), (8usize - claimed).div_ceil(2));
                visited.extend(share.0[owner].lock().by_ref());
                visited.extend(tail);
                assert_eq!(visited, (start..start + 8).collect::<Vec<_>>());
                assert!(share.take_suffix(owner).is_empty());
            }
        }
    }

    #[test]
    fn skipping_empty_databases_preserves_the_image_and_worker_count() {
        let dir = tempfile::tempdir().unwrap();
        let config = spill(dir.path());
        let store = store::new_store(5);
        let empty =
            freeze_with_threads(&store, None, true, Some(&config), 2, (true, false)).unwrap();
        assert!(empty.worker_times.is_empty());
        assert_eq!(empty.dbs.len(), 5);
        assert!(empty.dbs.iter().all(|db| db.encoded.is_empty()));
        assert!(empty.into_payload().unwrap() == kept(&store));

        let key = Key::from(&b"field"[..]);
        let mut dbs: Vec<_> = (0..5).map(|_| HashMap::new()).collect();
        dbs[1].insert(key.clone(), hash("a", "b"));
        dbs[3].insert(Key::from(&b"value"[..]), string("c"));
        restore_into_store(dbs, &store);
        let mut times = vec![HashMap::new(); 5];
        times[1].insert(key, unix_ms_now() + 3_600_000);
        restore_expiries_into_store(times, &store);
        let mixed =
            freeze_with_threads(&store, None, true, Some(&config), 2, (true, false)).unwrap();
        assert_eq!(mixed.worker_times.len(), 1);
        assert!(mixed.into_payload().unwrap() == kept(&store));
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn two_workers_preserve_shard_order_across_spills_and_databases() {
        let dir = tempfile::tempdir().unwrap();
        let store = dataset();
        let config = spill(dir.path());
        assert_eq!(assert_same_capture(&store, &config, 2), 2);
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn parallel_capture_matches_serial_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(assert_same_capture(&dataset(), &spill(dir.path()), 4), 4);
    }

    fn big_zset(n: u32, ties: bool) -> KiviDBValue {
        let mut set = SortedSetInner::new();
        for i in (0..n).rev() {
            let score = if ties {
                3.0
            } else if i == 0 {
                f64::NEG_INFINITY
            } else if i + 1 == n {
                f64::INFINITY
            } else {
                (f64::from(i / 9) - 400.0) / 13.0
            };
            assert!(set.insert_bytes(&i.to_le_bytes(), score));
        }
        KiviDBValue::SortedSet(Arc::new(parking_lot::RwLock::new(set)))
    }

    fn packed_sequence(n: usize, plain: bool) -> KiviDBValue {
        let mut list = ListValues::new();
        for i in 0..n {
            match i % 509 {
                0 => list.push_back(&[]),
                1 => list.push_back(&[0xff; 128]),
                2 => list.push_back(&[0; 127]),
                _ => list.push_back(&i.to_le_bytes()),
            }
        }
        if plain {
            assert!(list.set(0, &[1; 2048]));
            assert!(!list.is_packed());
        } else if n > 1000 {
            // Leave both edges and an interior chunk only partly full.
            list.push_front(b"head");
            assert!(list.insert(n / 2, b"middle"));
            list.retain_range(0, n);
            assert_eq!(list.len(), n);
            assert!(list.is_packed());
        }
        KiviDBValue::List(Arc::new(parking_lot::RwLock::new(list)))
    }

    #[test]
    fn list_ranges_match_serial_at_threshold_and_after_edits() {
        let dir = tempfile::tempdir().unwrap();
        let spill = spill(dir.path());
        for (n, plain, expected) in [
            (64, false, 1),
            (131_071, false, 1),
            (131_072, false, 2),
            (196_609, false, 3),
            (131_073, true, 1),
        ] {
            let store = store::new_store(1);
            let db = HashMap::from([(Key::from(&b"q"[..]), packed_sequence(n, plain))]);
            restore_into_store(vec![db], &store);
            assert_eq!(assert_same_capture(&store, &spill, 5), expected);
            if n == 131_072 {
                assert_eq!(assert_same_capture(&store, &spill, 2), 1);
                assert_eq!(assert_same_capture(&store, &spill, 3), 1);
                assert_eq!(assert_same_capture(&store, &spill, 4), 2);
            }
        }
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn list_parts_start_the_writer_at_the_first_batch_or_a_boundary() {
        let dir = tempfile::tempdir().unwrap();
        for (queue, list, full, sent) in [
            (SPILL_QUEUE, true, 4, 0),
            (SPILL_QUEUE, true, 5, 5),
            (SPILL_QUEUE, true, 6, 6),
            (SPILL_QUEUE, true, 7, 7),
            (SPILL_QUEUE, false, 1, 1),
            (2, true, 2, 2),
            (1, true, 1, 1),
        ] {
            let spill = Spill {
                part: 257,
                queue,
                ..spill(dir.path())
            };
            let mut streams = [SpillStream::default()];
            let mut out = SpillingBuf::new(Some((&spill, 0, &mut streams[0])));
            out.batch_list = list;
            let input: Vec<_> = (0..full * spill.part + 17).map(|n| n as u8).collect();
            out.write_all(&input).unwrap();
            assert_eq!(out.spill.as_ref().unwrap().2.sent, sent);
            assert_eq!(out.waiting.len(), full - sent);
            assert_eq!(out.counted.bytes(), out.waiting.len() * spill.part);
            out.end_piece().unwrap();
            assert!(out.waiting.is_empty());
            assert!(out.spill.as_ref().unwrap().2.writer.is_some());
            assert_eq!(out.counted.bytes(), 0);
            out.write_all(b"tail").unwrap();
            let (encoded, mut counted) = out.finish().unwrap();
            streams[0].captured(&spill);
            let mut bytes = Vec::new();
            encoded
                .write_to(&mut bytes, &mut streams, &mut counted, &mut Vec::new())
                .unwrap();
            assert_eq!(&bytes[..input.len()], input);
            assert_eq!(&bytes[input.len()..], b"tail");
        }
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn another_type_flushes_the_pending_list_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let spill = Spill {
            part: 113,
            queue: SPILL_QUEUE,
            ..spill(dir.path())
        };
        for full in [1, LIST_FIRST_BATCH - 1] {
            let mut streams = [SpillStream::default()];
            let mut out = SpillingBuf::new(Some((&spill, 0, &mut streams[0])));
            let prefix = vec![1; full * spill.part + 1];
            out.batch_list = true;
            out.write_all(&prefix).unwrap();
            assert!(!out.waiting.is_empty());
            out.batch_list = false;
            let suffix = vec![2; spill.part];
            out.write_all(&suffix).unwrap();
            assert!(out.waiting.is_empty());
            assert_eq!(out.counted.bytes(), 0);
            let (encoded, mut counted) = out.finish().unwrap();
            streams[0].captured(&spill);
            let mut bytes = Vec::new();
            encoded
                .write_to(&mut bytes, &mut streams, &mut counted, &mut Vec::new())
                .unwrap();
            assert_eq!(bytes, [prefix, suffix].concat());
            assert_eq!(counted.bytes(), 0);
        }
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn a_slow_writer_keeps_the_batched_list_tail_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let stalled = Arc::new(AtomicBool::new(true));
        let spill = Spill {
            part: 113,
            queue: SPILL_QUEUE,
            waits: false,
            stalled: Some(stalled.clone()),
            ..spill(dir.path())
        };
        let mut streams = [SpillStream::default()];
        let mut out = SpillingBuf::new(Some((&spill, 0, &mut streams[0])));
        out.batch_list = true;
        let data: Vec<_> = (0..spill.part * 11 + 5).map(|i| (i % 251) as u8).collect();
        out.write_all(&data).unwrap();
        let (encoded, mut counted) = out.finish().unwrap();
        streams[0].captured(&spill);
        assert_eq!(streams[0].sent, spill.queue);
        assert_eq!(counted.bytes(), (12 - spill.queue) * spill.part);
        stalled.store(false, Ordering::Release);
        let mut bytes = Vec::new();
        encoded
            .write_to(&mut bytes, &mut streams, &mut counted, &mut Vec::new())
            .unwrap();
        assert_eq!(bytes, data);
        assert_eq!(counted.bytes(), 0);
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn batched_lists_and_an_intervening_hash_match_serial_capture() {
        let dir = tempfile::tempdir().unwrap();
        let config = Spill {
            part: 257,
            queue: SPILL_QUEUE,
            ..spill(dir.path())
        };
        // One key per shard fixes their order. A short first list leaves
        // parts for the hash to flush, a longer one fills the first batch.
        for n in [32, 128] {
            let store = store::new_store(1);
            let values = [
                packed_sequence(n, false),
                hash("k", &"v".repeat(2 * config.part)),
                packed_sequence(65, false),
                packed_sequence(257, false),
            ];
            let db = values
                .into_iter()
                .enumerate()
                .map(|(shard, value)| {
                    let key = (0..)
                        .map(|i| format!("key:{i}"))
                        .find(|k| store::shard_index(store[0].len(), k) == shard)
                        .unwrap();
                    (Key::from(key.as_bytes()), value)
                })
                .collect();
            restore_into_store(vec![db], &store);
            let run: Vec<_> = store[0][..4].iter().collect();
            let capture = |scanners, slots| {
                let scanning = std::sync::atomic::AtomicUsize::new(scanners);
                let mut stream = SpillStream::default();
                let (mut part, suffix) = capture_slot(
                    false,
                    &run,
                    Some((&config, 0, &mut stream)),
                    &AtomicBool::new(false),
                    (scanners > 0).then_some((&scanning, slots)),
                    None,
                )
                .unwrap();
                assert!(suffix.is_none() && part.deferred.is_empty());
                assert!(stream.sent >= LIST_FIRST_BATCH);
                stream.captured(&config);
                let mut bytes = Vec::new();
                part.encoded
                    .write_to(
                        &mut bytes,
                        &mut [stream],
                        &mut part.counted,
                        &mut Vec::new(),
                    )
                    .unwrap();
                bytes
            };
            let serial = capture(0, 1);
            assert_eq!(capture(4, 4), serial);
            assert_eq!(capture(4, 5), serial);
        }
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn list_ranges_follow_item_counts_after_removals() {
        let dir = tempfile::tempdir().unwrap();
        let config = spill(dir.path());
        let width = crate::packed_list::CHUNK_ENTRIES;
        for sparse_head in [true, false] {
            let mut list = ListValues::new();
            // Leave just over half a chunk so adjacent chunks cannot merge.
            for i in 0..(8192 * width) {
                if (i < 4096 * width) == sparse_head && i % width > width / 2 {
                    list.push_back(b"remove");
                } else {
                    list.push_back(&i.to_le_bytes());
                }
            }
            assert_eq!(list.remove_matching(b"remove", 0), 4096 * (width / 2 - 1));
            let packed = list.as_packed().unwrap();
            assert_eq!(packed.chunk_count(), 8192);
            for workers in 2..=4 {
                for j in 1..workers {
                    let at = list.len() * j / workers;
                    let end = packed.nearest_chunk_boundary(at);
                    let items: usize = (0..end).map(|k| packed.chunk_size(k).0).sum();
                    assert!(items.abs_diff(at) <= width / 2);
                }
            }
            let store = store::new_store(1);
            let value = KiviDBValue::List(Arc::new(parking_lot::RwLock::new(list)));
            restore_into_store(vec![HashMap::from([(Key::from("list"), value)])], &store);
            assert_eq!(assert_same_capture(&store, &config, 8), 4);
        }
    }

    #[test]
    fn small_lists_cross_spill_boundaries_without_deferral() {
        let dir = tempfile::tempdir().unwrap();
        let store = store::new_store(1);
        let db = [1, 63, 64, 65, 8_192]
            .into_iter()
            .map(|n| {
                (
                    Key::from(format!("list:{n}").as_bytes()),
                    packed_sequence(n, false),
                )
            })
            .collect();
        restore_into_store(vec![db], &store);
        let config = Spill {
            part: 257,
            ..spill(dir.path())
        };
        for slots in [2, 3, 4] {
            assert_eq!(assert_same_capture(&store, &config, slots), 1);
        }
        let bad = spill(&dir.path().join("missing"));
        let result = freeze_with_threads(&store, None, true, Some(&bad), 3, (true, false))
            .and_then(FrozenDataset::into_payload);
        assert!(result.is_err());
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn list_hash_and_rank_jobs_share_slots_across_databases() {
        let dir = tempfile::tempdir().unwrap();
        let store = store::new_store(2);
        let key = Key::from(&b"sequence"[..]);
        let mut first = HashMap::from([
            (key.clone(), packed_sequence(131_073, false)),
            (Key::from(&b"ranks"[..]), big_zset(131_072, true)),
            (Key::from(&b"fields"[..]), big_hash(65_536)),
            (Key::from(&b"short"[..]), packed_sequence(128, false)),
        ]);
        for i in 0..64 {
            first.insert(Key::from(format!("small:{i}").as_bytes()), hash("f", "v"));
        }
        let second = HashMap::from([(key.clone(), packed_sequence(196_609, false))]);
        restore_into_store(vec![first, second], &store);
        restore_expiries_into_store(
            vec![
                HashMap::from([(key, unix_ms_now() + 3_600_000)]),
                HashMap::new(),
            ],
            &store,
        );
        let spill = spill(dir.path());
        assert_eq!(assert_same_capture(&store, &spill, 2), 2);
        assert_eq!(assert_same_capture(&store, &spill, 4), 3);
        let serial = freeze_with_threads(&store, None, true, None, 4, (true, false)).unwrap();
        assert_eq!(serial.worker_times.len(), 1);
        let nested = {
            let _write = crate::write_gate::enter();
            let cut = crate::write_gate::cut();
            assert!(cut.is_none());
            freeze_disk_at_cut(&mut on_disk::Turn::default(), &store, None, cut.as_ref()).unwrap()
        };
        assert_eq!(nested.worker_times.len(), 1);
        assert!(nested.into_payload().unwrap() == serial.into_payload().unwrap());
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn split_list_survives_stalled_spill_and_releases_on_error() {
        let store = store::new_store(1);
        let db = HashMap::from([(Key::from(&b"one"[..]), packed_sequence(131_072, false))]);
        restore_into_store(vec![db], &store);
        let dir = tempfile::tempdir().unwrap();
        let stalled = Arc::new(AtomicBool::new(true));
        let slow = Spill {
            waits: false,
            stalled: Some(stalled.clone()),
            ..spill(dir.path())
        };
        let frozen = freeze_with_threads(&store, None, true, Some(&slow), 4, (true, false));
        stalled.store(false, Ordering::Release);
        let frozen = frozen.unwrap();
        assert_eq!(frozen.worker_times.len(), 2);
        assert!(pieces(&frozen, 0).any(|p| matches!(p, Piece::Held(_))));
        for slot in 0..2 {
            assert!(
                pieces(&frozen, 0)
                    .any(|p| matches!(p, Piece::Spilled { stream, .. } if *stream == slot))
            );
        }
        assert!(frozen.into_payload().unwrap() == kept(&store));
        let bad = spill(&dir.path().join("missing"));
        assert!(
            freeze_with_threads(&store, None, true, Some(&bad), 4, (true, false))
                .and_then(FrozenDataset::into_payload)
                .is_err()
        );
        assert_eq!(assert_same_capture(&store, &spill(dir.path()), 4), 2);
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn split_sorted_set_matches_serial_through_score_ties() {
        let dir = tempfile::tempdir().unwrap();
        let spill = spill(dir.path());
        for (n, workers) in [(16, 1), (131_071, 1), (131_072, 2), (196_609, 3)] {
            let store = store::new_store(1);
            let key = Key::from(&b"tied"[..]);
            let db = HashMap::from([(key, big_zset(n, true))]);
            restore_into_store(vec![db], &store);
            assert_eq!(assert_same_capture(&store, &spill, 5), workers);
        }
        assert_eq!(listing(dir.path()), 0);
    }

    /// Sorted sets and hashes kept out of eviction (`BLESS`) are written with
    /// their mark whether they are captured by range or whole (a packed hash,
    /// a hash table, a sorted set below the split): the same bytes as a
    /// serial capture, which writes the mark (`TAG_BLESSED` after the key,
    /// before the type), and loaded back with it.
    #[test]
    fn split_collections_keep_the_bless_mark() {
        let dir = tempfile::tempdir().unwrap();
        let spill = spill(dir.path());
        let store = store::new_store(1);
        let mut table = crate::types::HashFields::table_with_capacity(0);
        for i in 0..1_000u32 {
            table.insert_bytes(&i.to_le_bytes(), &i.to_be_bytes());
        }
        assert!(table.table().is_some());
        let marked: [(&[u8], KiviDBValue, u8); 8] = [
            (b"list:large", packed_sequence(131_072, false), TAG_LIST),
            (b"list:small", packed_sequence(48, false), TAG_LIST),
            (b"list:plain", packed_sequence(20, true), TAG_LIST),
            (b"zset:large", big_zset(131_072, false), TAG_SORTEDSET),
            (b"zset:small", big_zset(20, false), TAG_SORTEDSET),
            (b"hash:large", big_hash(131_072), TAG_HASH),
            (
                b"hash:table",
                KiviDBValue::Hash(Arc::new(parking_lot::RwLock::new(table))),
                TAG_HASH,
            ),
            (b"hash:packed", hash("k", "v"), TAG_HASH),
        ];
        let tags: Vec<_> = marked
            .iter()
            .map(|(k, _, tag)| (k.to_vec(), *tag))
            .collect();
        let mut db: HashMap<_, _> = marked
            .into_iter()
            .map(|(key, value, _)| (Key::from(key), value))
            .collect();
        db.insert(Key::from(&b"zset:plain"[..]), big_zset(131_072, true));
        db.insert(Key::from(&b"hash:plain"[..]), big_hash(131_072));
        restore_into_store(vec![db], &store);
        let keys: Vec<_> = tags.iter().map(|(k, _)| Key::from(k.as_slice())).collect();
        assert_eq!(restore_blessed_into_store(vec![keys], &store), tags.len());
        assert!(assert_same_capture(&store, &spill, 5) > 1);
        let image = freeze_with_threads(&store, None, true, Some(&spill), 5, (true, false))
            .unwrap()
            .into_payload()
            .unwrap();
        for (key, tag) in &tags {
            let mut written = (key.len() as u32).to_le_bytes().to_vec();
            written.extend_from_slice(key);
            written.extend_from_slice(&[TAG_BLESSED, *tag]);
            assert!(
                image.windows(written.len()).any(|w| w == written),
                "{key:?} is written with its mark"
            );
        }
        let loaded = load_snapshot_bytes(&image).unwrap();
        let mut back: Vec<Vec<u8>> = loaded.blessed[0]
            .iter()
            .map(|k| k.as_ref().to_vec())
            .collect();
        back.sort();
        let mut want: Vec<Vec<u8>> = tags.into_iter().map(|(k, _)| k).collect();
        want.sort();
        assert_eq!(back, want);
        let fresh = store::new_store(1);
        restore_into_store(loaded.dbs, &fresh);
        assert_eq!(
            restore_blessed_into_store(loaded.blessed, &fresh),
            want.len()
        );
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn split_sorted_sets_preserve_member_bits_key_order_and_expiries() {
        let dir = tempfile::tempdir().unwrap();
        let store = store::new_store(2);
        let a = Key::from(&b"large:a"[..]);
        let until = unix_ms_now() + 3_600_000;
        let mut first = HashMap::from([
            (a.clone(), big_zset(196_609, false)),
            (Key::from(&b"large:b"[..]), big_zset(131_072, true)),
            (Key::from(&b"large:c"[..]), big_zset(131_073, false)),
        ]);
        for i in 0..64 {
            first.insert(Key::from(format!("small:{i}").as_bytes()), hash("k", "v"));
        }
        let second = HashMap::from([
            (Key::from(&b"small"[..]), big_zset(23, false)),
            (Key::from(&b"reused"[..]), big_zset(131_073, false)),
        ]);
        restore_into_store(vec![first, second], &store);
        restore_expiries_into_store(vec![HashMap::from([(a, until)]), HashMap::new()], &store);
        let spill = spill(dir.path());
        assert_eq!(assert_same_capture(&store, &spill, 4), 3);
        assert_eq!(assert_same_capture(&store, &spill, 2), 2);
        let serial = freeze_dataset_for_disk(&store, None).unwrap();
        assert_eq!(serial.worker_times.len(), 1);
        let nested = {
            let _write = crate::write_gate::enter();
            let cut = crate::write_gate::cut();
            assert!(cut.is_none());
            freeze_disk_at_cut(&mut on_disk::Turn::default(), &store, None, cut.as_ref()).unwrap()
        };
        assert_eq!(nested.worker_times.len(), 1);
        assert!(nested.into_payload().unwrap() == serial.into_payload().unwrap());
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn split_sorted_set_spills_with_a_slow_or_failing_writer() {
        let store = store::new_store(1);
        let db = HashMap::from([(Key::from(&b"one"[..]), big_zset(131_072, true))]);
        restore_into_store(vec![db], &store);
        let dir = tempfile::tempdir().unwrap();
        let stalled = Arc::new(AtomicBool::new(true));
        let slow = Spill {
            waits: false,
            stalled: Some(stalled.clone()),
            ..spill(dir.path())
        };
        let frozen = freeze_with_threads(&store, None, true, Some(&slow), 2, (true, false));
        stalled.store(false, Ordering::Release);
        let frozen = frozen.unwrap();
        assert_eq!(frozen.worker_times.len(), 2);
        assert!(pieces(&frozen, 0).any(|piece| matches!(piece, Piece::Held(_))));
        for slot in 0..2 {
            assert!(
                pieces(&frozen, 0)
                    .any(|p| matches!(p, Piece::Spilled { stream, .. } if *stream == slot))
            );
        }
        assert!(frozen.into_payload().unwrap() == kept(&store));
        let bad = spill(&dir.path().join("missing"));
        let result = freeze_with_threads(&store, None, true, Some(&bad), 2, (true, false))
            .and_then(FrozenDataset::into_payload);
        assert!(result.is_err());
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn packed_hashes_match_serial_for_short_and_escaped_fields() {
        let dir = tempfile::tempdir().unwrap();
        let store = store::new_store(1);
        let mut fields = crate::types::HashFields::default();
        for i in 0..64u8 {
            fields.insert_bytes(&[b'a', i], &[i; 64]);
        }
        fields.insert_bytes(b"", b"");
        fields.insert_bytes(&[0, 0xff], &[0x80, 0]);
        assert!(!fields.is_table());
        let value = KiviDBValue::Hash(Arc::new(parking_lot::RwLock::new(fields)));
        restore_into_store(
            vec![HashMap::from([(Key::from(&b"packed"[..]), value)])],
            &store,
        );
        for part in [31, 64, 127, 512, 1 << 20] {
            let config = Spill {
                part,
                ..spill(dir.path())
            };
            assert_eq!(assert_same_capture(&store, &config, 4), 1);
        }
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn hash_pairs_match_on_both_sides_of_the_split_threshold() {
        let dir = tempfile::tempdir().unwrap();
        let store = store::new_store(1);
        let mut fields = crate::types::HashFields::table_with_capacity(65_536);
        for i in 0..128u8 {
            let len = [0, 1, 7, 31, 47, 48, 49, 64, 256, 513][usize::from(i) % 10];
            fields.insert_bytes(&[i, 0, 255], &vec![i; len]);
        }
        fields.insert_bytes(b"", b"");
        fields.insert_bytes(b"ascii", b"short");
        for n in 0..65_405u32 {
            fields.insert_bytes(&n.to_be_bytes(), &n.to_le_bytes());
        }
        assert_eq!(fields.len(), 65_535);
        let fields = Arc::new(parking_lot::RwLock::new(fields));
        let value = KiviDBValue::Hash(fields.clone());
        restore_into_store(
            vec![HashMap::from([(Key::from(&b"pairs"[..]), value)])],
            &store,
        );
        let config = Spill {
            part: 4093,
            ..spill(dir.path())
        };
        assert_eq!(assert_same_capture(&store, &config, 4), 1);
        fields.write().insert_bytes(b"one-more", b"");
        for part in [4093, 4096, 1 << 20] {
            let config = Spill {
                part,
                ..spill(dir.path())
            };
            assert_eq!(assert_same_capture(&store, &config, 4), 2);
        }
        assert_eq!(listing(dir.path()), 0);
    }

    fn big_hash(n: u32) -> KiviDBValue {
        let mut fields = crate::types::HashFields::with_capacity(n as usize);
        for i in 0..n {
            fields.insert_bytes(&i.to_le_bytes(), &i.to_be_bytes());
        }
        KiviDBValue::Hash(Arc::new(parking_lot::RwLock::new(fields)))
    }

    #[test]
    fn split_hash_captures_both_arrays_during_a_resize() {
        let mut fields = crate::types::HashFields::table_with_capacity(0);
        for i in 0..262_144u32 {
            fields.insert_bytes(&i.to_le_bytes(), &i.to_be_bytes());
            if fields.len() >= 65_536 && fields.table().unwrap().resizing() {
                break;
            }
        }
        // Move some groups into the new array, leaving the rest in the old one.
        let n = fields.len() as u32;
        for i in n..n + 64 {
            fields.insert_bytes(&i.to_le_bytes(), &i.to_be_bytes());
        }
        assert!(fields.table().unwrap().resizing());
        let count = fields.len();
        let store = store::new_store(1);
        let value = KiviDBValue::Hash(Arc::new(parking_lot::RwLock::new(fields)));
        restore_into_store(vec![HashMap::from([(Key::from(&b"h"[..]), value)])], &store);
        let dir = tempfile::tempdir().unwrap();
        let spill = spill(dir.path());
        for threads in [2, 4] {
            assert!(assert_same_capture(&store, &spill, threads) >= 2);
        }

        // Both writers share the table walk. Check the loaded fields against
        // the original sequence independently of either traversal.
        let image = freeze_with_threads(&store, None, true, Some(&spill), 4, (true, false))
            .unwrap()
            .into_payload()
            .unwrap();
        let loaded = load_snapshot_bytes(&image).unwrap();
        let KiviDBValue::Hash(hash) = &loaded.dbs[0][&b"h"[..]] else {
            panic!("expected a hash");
        };
        let hash = hash.read();
        assert_eq!(hash.len(), count);
        for i in 0..count as u32 {
            assert_eq!(
                hash.get_bytes(&i.to_le_bytes()),
                Some(i.to_be_bytes().as_slice()),
                "field {i}"
            );
        }
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn split_hashes_keep_their_place_in_a_small_database() {
        let dir = tempfile::tempdir().unwrap();
        let store = store::new_store(2);
        let a = Key::from(&b"large:a"[..]);
        let until = unix_ms_now() + 3_600_000;
        let mut first = HashMap::from([
            (a.clone(), big_hash(196_609)),
            (Key::from(&b"large:b"[..]), big_hash(131_072)),
            (Key::from(&b"large:c"[..]), big_hash(131_073)),
        ]);
        for i in 0..64 {
            first.insert(Key::from(format!("small:{i}").as_bytes()), hash("k", "v"));
        }
        let mut timed = crate::types::HashInner::new();
        timed.fields.insert_bytes("f", b"v");
        timed.expiries.insert("f", until);
        first.insert(
            Key::from(&b"timed"[..]),
            KiviDBValue::HashEx(Arc::new(parking_lot::RwLock::new(timed))),
        );
        restore_into_store(vec![first, HashMap::new()], &store);
        restore_expiries_into_store(vec![HashMap::from([(a, until)]), HashMap::new()], &store);
        let spill = spill(dir.path());
        // Three hashes can use three streams, but the spare slot is
        // reserved for the spill writers on this four-slot capture.
        assert_eq!(assert_same_capture(&store, &spill, 4), 3);
        assert_eq!(assert_same_capture(&store, &spill, 3), 3);
        assert_eq!(assert_same_capture(&store, &spill, 2), 2);
        // No proof of a cut: a disk image must stay on its shard worker.
        let unsplit =
            freeze_with_threads(&store, None, true, Some(&spill), 4, (false, false)).unwrap();
        assert_eq!(unsplit.worker_times.len(), 1);
        assert!(unsplit.into_payload().unwrap() == kept(&store));
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn split_hash_spills_with_a_slow_or_failing_writer() {
        let store = store::new_store(1);
        let db = HashMap::from([(Key::from(&b"one"[..]), big_hash(131_072))]);
        restore_into_store(vec![db], &store);
        let dir = tempfile::tempdir().unwrap();
        let stalled = Arc::new(AtomicBool::new(true));
        let slow = Spill {
            waits: false,
            stalled: Some(stalled.clone()),
            ..spill(dir.path())
        };
        let frozen = freeze_with_threads(&store, None, true, Some(&slow), 2, (true, false));
        stalled.store(false, Ordering::Release);
        let frozen = frozen.unwrap();
        assert_eq!(frozen.worker_times.len(), 2);
        assert!(pieces(&frozen, 0).any(|piece| matches!(piece, Piece::Held(_))));
        for slot in 0..2 {
            assert!(
                pieces(&frozen, 0)
                    .any(|p| matches!(p, Piece::Spilled { stream, .. } if *stream == slot))
            );
        }
        assert!(frozen.into_payload().unwrap() == kept(&store));
        let bad = spill(&dir.path().join("missing"));
        let result = freeze_with_threads(&store, None, true, Some(&bad), 2, (true, false))
            .and_then(FrozenDataset::into_payload);
        assert!(result.is_err());
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn cancelled_collection_ranges_never_start_a_writer() {
        let dir = tempfile::tempdir().unwrap();
        let config = spill(dir.path());
        let store = store::new_store(1);
        let key = Key::from(&b"cancel"[..]);
        let shard = store::shard_index(store[0].len(), "cancel");
        restore_into_store(vec![HashMap::from([(key, big_hash(196_608))])], &store);
        assert_eq!(assert_same_capture(&store, &config, 4), 3);
        let failed = AtomicBool::new(false);
        let scanning = std::sync::atomic::AtomicUsize::new(1);
        let mut streams = [SpillStream::default(), SpillStream::default()];
        let (mut part, _) = capture_slot(
            false,
            &[&store[0][shard]],
            Some((&config, 0, &mut streams[0])),
            &failed,
            Some((&scanning, 2)),
            None,
        )
        .unwrap();
        assert_eq!(part.deferred.len(), 1);
        failed.store(true, Ordering::Relaxed);
        let error = large_collection::finish(
            vec![(0, part.deferred)],
            &mut [part.encoded],
            &config,
            &mut streams,
            &mut Vec::new(),
            &mut part.counted,
            &failed,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert!(streams.iter().all(|stream| stream.writer.is_none()));
        assert_eq!(listing(dir.path()), 0);
    }

    #[test]
    fn a_short_piece_before_a_range_needs_no_writer() {
        let dir = tempfile::tempdir().unwrap();
        let spill = spill(dir.path());
        let mut stream = SpillStream::default();
        let mut out = SpillingBuf::new(Some((&spill, 0, &mut stream)));
        out.write_all(b"small").unwrap();
        out.end_piece().unwrap();
        out.write_all(b"tail").unwrap();
        let (encoded, mut counted) = out.finish().unwrap();
        assert!(stream.writer.is_none());
        assert_eq!(stream.buffers, 0);
        let mut bytes = Vec::new();
        encoded
            .write_to(&mut bytes, &mut [stream], &mut counted, &mut Vec::new())
            .unwrap();
        assert_eq!(bytes, b"smalltail");
        assert_eq!(counted.bytes(), 0);
    }

    #[test]
    fn mixed_batches_keep_spilled_neighbors_and_early_results_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let config = spill(dir.path());
        let store = store::new_store(1);
        let mut db = HashMap::new();
        let mut names = (0u32..)
            .map(|i| format!("key:{i}"))
            .filter(|key| store::shard_index(store[0].len(), key) == 0);
        for i in 0..6 {
            let key = Key::from(names.next().unwrap().as_bytes());
            db.insert(
                key,
                match i {
                    0 => big_hash(131_072),
                    2 => big_hash(65_537),
                    3 => packed_sequence(131_073, false),
                    _ => big_zset(131_073, true),
                },
            );
        }
        for name in names.take(12) {
            db.insert(
                Key::from(name.as_bytes()),
                hash("k", &"v".repeat(config.part + 7)),
            );
        }
        restore_into_store(vec![db], &store);
        let run = [&store[0][0]];
        let failed = AtomicBool::new(false);
        // Simulate the last worker and a worker whose peer is still scanning.
        let capture = |scanners, slots| {
            let scanning = std::sync::atomic::AtomicUsize::new(scanners);
            let mut streams: Vec<_> = (0..slots).map(|_| SpillStream::default()).collect();
            let (mut part, _) = capture_slot(
                false,
                &run,
                Some((&config, 0, &mut streams[0])),
                &failed,
                (scanners > 0).then_some((&scanning, slots)),
                None,
            )
            .unwrap();
            let early = part.deferred.iter().filter(|item| item.is_ready()).count();
            let keys = if slots >= 4 { 6 } else { 5 };
            assert_eq!(early, if scanners == 2 { keys - 1 } else { 0 });
            assert_eq!(part.deferred.len(), if scanners == 0 { 0 } else { keys });
            let mut encoded = [part.encoded];
            if !part.deferred.is_empty() {
                large_collection::finish(
                    vec![(0, part.deferred)],
                    &mut encoded,
                    &config,
                    &mut streams,
                    &mut Vec::new(),
                    &mut part.counted,
                    &failed,
                )
                .unwrap();
            }
            for stream in &mut streams {
                stream.captured(&config);
            }
            let [output] = encoded;
            let mut bytes = Vec::new();
            output
                .write_to(&mut bytes, &mut streams, &mut part.counted, &mut Vec::new())
                .unwrap();
            bytes
        };
        let expected = capture(0, 1);
        for slots in [2, 3, 4] {
            assert!(capture(1, slots) == expected);
            assert!(capture(2, slots) == expected);
        }
        assert_eq!(listing(dir.path()), 0);
    }

    fn pieces(frozen: &FrozenDataset, db: usize) -> impl Iterator<Item = &Piece> {
        frozen.dbs[db]
            .encoded
            .iter()
            .flat_map(|part| part.pieces.iter())
    }

    fn listing(dir: &std::path::Path) -> usize {
        std::fs::read_dir(dir).unwrap().count()
    }

    /// Several capture threads spill, the spill of each thread is used by
    /// that thread of every database (one file a thread, whatever the
    /// databases), and a value larger than several parts is spilled across
    /// them. Nothing is left in the directory.
    #[test]
    fn a_capture_that_spills_lays_out_the_same_image() {
        let store = dataset();
        let dir = tempfile::tempdir().unwrap();
        let spill = spill(dir.path());
        let spilling = freeze(
            &mut on_disk::Turn::default(),
            &store,
            None,
            true,
            Some(&spill),
            true,
        )
        .unwrap();
        let threads = crate::cpus::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, 8);
        assert_eq!(spilling.spills.len(), threads);
        let streams = |db: usize| {
            let mut streams: Vec<usize> = pieces(&spilling, db)
                .map(|piece| match piece {
                    Piece::Spilled { stream, .. } => *stream,
                    Piece::Held(_) => panic!("database {db}: a piece held with `waits`"),
                })
                .collect();
            streams.dedup();
            streams
        };
        let first = streams(0);
        assert!(
            first.len() >= threads.min(2),
            "database 0 spilled through {first:?}"
        );
        assert!(first.iter().all(|&stream| stream < threads));
        // Under 100,000 keys: one capture thread, the first one's spill.
        assert_eq!(streams(1), vec![0], "database 1");
        assert!(streams(2).is_empty(), "database 2 has strings only");
        assert_eq!(listing(dir.path()), 0);

        let image = spilling.into_payload().unwrap();
        let kept = kept(&store);
        assert_eq!(image.len(), kept.len());
        assert!(image == kept, "the images differ");
        assert_eq!(listing(dir.path()), 0);
        let loaded = load_snapshot_from(image.as_slice()).unwrap();
        assert_eq!(loaded.dbs[0].len(), 121_004);
        assert_eq!(loaded.dbs[1].len(), 1);
        assert_eq!(loaded.dbs[2].len(), 100);
    }

    /// A writer that does not keep up (here: writes nothing until the
    /// capture is over): a capture thread does not wait for it, it holds
    /// the parts that do not fit in the queue in memory. The image is the
    /// same.
    #[test]
    fn a_capture_whose_writer_is_behind_holds_the_rest() {
        let store = dataset();
        let dir = tempfile::tempdir().unwrap();
        let stalled = Arc::new(AtomicBool::new(true));
        let spill = Spill {
            waits: false,
            stalled: Some(stalled.clone()),
            ..spill(dir.path())
        };
        let spilling = freeze(
            &mut on_disk::Turn::default(),
            &store,
            None,
            true,
            Some(&spill),
            true,
        )
        .unwrap();
        let (mut held, mut spilled) = (0, 0);
        for db in 0..3 {
            for piece in pieces(&spilling, db) {
                match piece {
                    Piece::Held(_) => held += 1,
                    Piece::Spilled { .. } => spilled += 1,
                }
            }
        }
        assert!(spilled > 0, "nothing was queued");
        assert!(
            spilled <= spilling.spills.len() * spill.queue,
            "{spilled} parts queued to writers that took none"
        );
        assert!(held > spilled, "{held} held, {spilled} queued");
        stalled.store(false, Ordering::Release);
        let image = spilling.into_payload().unwrap();
        assert!(image == kept(&store), "the images differ");
        assert_eq!(listing(dir.path()), 0);
    }

    /// The named file, where there is no `O_TMPFILE`: removed once open.
    #[test]
    fn a_capture_spills_to_a_named_file_where_it_must() {
        let store = dataset();
        let dir = tempfile::tempdir().unwrap();
        let spill = Spill {
            named: true,
            ..spill(dir.path())
        };
        let spilling = freeze(
            &mut on_disk::Turn::default(),
            &store,
            None,
            true,
            Some(&spill),
            true,
        )
        .unwrap();
        let image = spilling.into_payload().unwrap();
        assert!(image == kept(&store), "the images differ");
        assert_eq!(listing(dir.path()), 0);
    }

    /// A spill file that reads back otherwise than it was written fails
    /// the image, rather than putting other bytes in it.
    #[cfg(unix)]
    #[test]
    fn a_spill_file_read_back_differently_fails_the_image() {
        use std::os::unix::fs::FileExt;
        let store = dataset();
        let dir = tempfile::tempdir().unwrap();
        let mut spilling = freeze(
            &mut on_disk::Turn::default(),
            &store,
            None,
            true,
            Some(&spill(dir.path())),
            true,
        )
        .unwrap();
        let written = spilling.spills[0].file().unwrap();
        let mut byte = [0u8; 1];
        written.file.read_exact_at(&mut byte, 100).unwrap();
        byte[0] ^= 0x20;
        written.file.write_all_at(&byte, 100).unwrap();
        let failed = spilling.into_payload().unwrap_err();
        assert_eq!(failed.kind(), io::ErrorKind::InvalidData, "{failed}");
    }

    /// A spill file that cannot be made (here: its directory is not there)
    /// fails the capture or the image, whichever comes to it first.
    #[test]
    fn a_spill_that_cannot_be_made_fails_the_save() {
        let store = dataset();
        let dir = tempfile::tempdir().unwrap();
        let spill = Spill {
            waits: false,
            ..spill(&dir.path().join("not-there"))
        };
        let image = freeze(
            &mut on_disk::Turn::default(),
            &store,
            None,
            true,
            Some(&spill),
            true,
        )
        .and_then(FrozenDataset::into_payload);
        assert!(image.is_err());
        assert_eq!(listing(dir.path()), 0);
    }
}

#[cfg(test)]
mod record_tests {
    use super::*;
    use std::sync::Arc;

    /// All there is of a time series comes back from its record, what its
    /// retention trimmed as well.
    #[test]
    fn a_series_comes_back_whole() {
        let mut ts = TsInner::new();
        ts.retention = 10;
        ts.duplicate_policy = crate::types::DuplicatePolicy::Sum;
        ts.ignore_max_time_diff = 3;
        ts.ignore_max_val_diff = 0.5;
        ts.labels.insert("k".into(), "v".into());
        for at in 1..=30 {
            ts.add_sample(at, at as f64 / 3.0).unwrap();
        }
        assert_eq!(ts.trimmed_to, 21);
        let before = format!("{ts:?}");
        let value = KiviDBValue::TimeSeries(Arc::new(parking_lot::RwLock::new(ts)));
        let record = record_of(&value).unwrap();
        let Some(KiviDBValue::TimeSeries(back)) = value_of_record(&record) else {
            panic!("no series");
        };
        assert_eq!(format!("{:?}", back.read()), before);
    }
}
