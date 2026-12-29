//! What a key's entry keeps of a value the storage tier has on disk.

use super::entry::Entry;
use super::shard_map::ValueRef;
use crate::sketch::Sketch;
use crate::sketch::redis_module;
use crate::tier::ExtentId;

/// Where a value on disk is, and what can be said of it without a read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnDisk {
    pub extent: ExtentId,
    pub kind: Kind,
    /// The length of the record's payload.
    pub len: u32,
    /// The key hash and database the record was written for, if they are not
    /// the ones of the key that has it now: it was renamed or moved since.
    pub record_of: Option<(u64, u16)>,
    /// When the first field of a [`Kind::HashEx`], or member of a
    /// [`Kind::SetEx`], is due: the sweep of those (`field_expiry`) has the
    /// value read back then, and not before. `None` for every other kind.
    pub due: Option<crate::types::FieldDeadline>,
    /// About how much a [`Kind::Json`] takes in memory, which its record does not
    /// tell: `[null,null]` is short, and its values are not. 0 for every other
    /// kind.
    pub in_memory: u32,
}

/// A value on disk, as a lookup gives it: no more than its key's entry, so
/// that [`ValueRef`] stays as small as a string needs it. Every `GET` hands
/// one on.
#[derive(Clone, Copy)]
pub struct DiskRef<'a>(Entry, std::marker::PhantomData<&'a [u8]>);

impl DiskRef<'_> {
    /// Of an entry whose value is on disk, which lives as long as this.
    #[inline(always)]
    pub(super) fn new(entry: Entry) -> Self {
        DiskRef(entry, std::marker::PhantomData)
    }

    /// Where the value is.
    pub fn at(self) -> OnDisk {
        self.0.disk_at()
    }

    /// The command needs the value after all: it is to be read back before
    /// the command runs again (`promote`). For what a lookup that does not
    /// ask for the value found; its shard is still locked.
    pub fn want(self) {
        let _ = self.0.wanted();
    }
}

/// A value's type, and how it is kept in memory where a type has two ways:
/// the variants of [`ValueRef`], with each kind of sketch its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    String,
    List,
    Hash,
    HashEx,
    Set,
    SetEx,
    SortedSet,
    Stream,
    Json,
    VectorSet,
    TimeSeries,
    Array,
    Bloom,
    Cuckoo,
    CountMin,
    TopK,
    TDigest,
}

impl Kind {
    /// Whether what it holds may have deadlines of its own: its entry keeps the
    /// first of them ([`OnDisk::due`]).
    #[inline]
    pub(super) fn has_deadlines(self) -> bool {
        matches!(self, Kind::HashEx | Kind::SetEx)
    }

    /// How many bytes its entry on disk keeps for this kind alone:
    /// [`OnDisk::due`], or [`OnDisk::in_memory`].
    #[inline]
    pub(super) fn own_bytes(self) -> usize {
        match self {
            Kind::HashEx | Kind::SetEx => 8,
            Kind::Json => 4,
            _ => 0,
        }
    }

    /// Every kind, each at its own number.
    pub const ALL: [Kind; 17] = [
        Kind::String,
        Kind::List,
        Kind::Hash,
        Kind::HashEx,
        Kind::Set,
        Kind::SetEx,
        Kind::SortedSet,
        Kind::Stream,
        Kind::Json,
        Kind::VectorSet,
        Kind::TimeSeries,
        Kind::Array,
        Kind::Bloom,
        Kind::Cuckoo,
        Kind::CountMin,
        Kind::TopK,
        Kind::TDigest,
    ];

    /// The kind of a value, wherever it is.
    pub fn of(value: ValueRef<'_>) -> Kind {
        match value {
            ValueRef::String(_) => Kind::String,
            ValueRef::List(_) => Kind::List,
            ValueRef::Hash(_) => Kind::Hash,
            ValueRef::HashEx(_) => Kind::HashEx,
            ValueRef::Set(_) => Kind::Set,
            ValueRef::SetEx(_) => Kind::SetEx,
            ValueRef::SortedSet(_) => Kind::SortedSet,
            ValueRef::Stream(_) => Kind::Stream,
            ValueRef::Json(_) => Kind::Json,
            ValueRef::VectorSet(_) => Kind::VectorSet,
            ValueRef::TimeSeries(_) => Kind::TimeSeries,
            ValueRef::Array(_) => Kind::Array,
            ValueRef::Sketch(sketch) => match &*sketch.read() {
                Sketch::Bloom(_) => Kind::Bloom,
                Sketch::Cuckoo(_) => Kind::Cuckoo,
                Sketch::CountMin(_) => Kind::CountMin,
                Sketch::TopK(_) => Kind::TopK,
                Sketch::TDigest(_) => Kind::TDigest,
            },
            ValueRef::OnDisk(disk) => disk.at().kind,
        }
    }

    /// What `TYPE` says of it.
    pub fn type_name(self) -> &'static str {
        match self {
            Kind::String => "string",
            Kind::List => "list",
            Kind::Hash | Kind::HashEx => "hash",
            Kind::Set | Kind::SetEx => "set",
            Kind::SortedSet => "zset",
            Kind::Stream => "stream",
            Kind::Json => "ReJSON-RL",
            Kind::VectorSet => "vectorset",
            Kind::TimeSeries => "TSDB-TYPE",
            Kind::Array => "array",
            Kind::Bloom => redis_module::BLOOM_TYPE,
            Kind::Cuckoo => redis_module::CUCKOO_TYPE,
            Kind::CountMin => redis_module::CMS_TYPE,
            Kind::TopK => redis_module::TOPK_TYPE,
            Kind::TDigest => redis_module::TDIGEST_TYPE,
        }
    }
}
