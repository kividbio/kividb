//! A key and its value in one block: what a bucket of a [`super::ShardMap`]
//! points to.
//!
//! As a `(Key, KiviDBValue)` in the table, every bucket was forty bytes, and
//! a table sits between half and seven eighths full: a key of a 100-byte
//! string cost the table about 86 bytes before its value's own block. Here a
//! bucket is the eight bytes of a [`Slot`], and the key, a header and (for a
//! string that fits) the value's bytes share one block, from the slabs when
//! it is small enough (`value_slab`, up to 4 KiB).
//!
//! **Layout.**
//!
//! ```text
//! 0   u32  holders (low 24 bits) | form (top 8)
//! 4   u32  access word: when last used, or how often (`eviction::Access`)
//! 8   u8   key length, or LONG_KEY: the length is a u32 after the header
//! 9   u8   flags: HAS_TTL, BLESSED, OTHERS_RECORD
//! 10  u16  length of an inline string, or of a record on disk
//! 12  [u32 position, u64 expiry time]   only with a time to live
//!     [u32 key length]   only for a long key
//!     key bytes
//!     an inline string's bytes, or, 8-aligned, a KiviDBValue kept whole,
//!     or where a value on disk is (below)
//! ```
//!
//! A string short enough is kept inline: one block for key and value, and
//! nothing else to visit. Anything else (a collection, or a string too long
//! to be inline) is its `KiviDBValue`, kept whole in the block: its handle
//! is borrowed in place, so a collection is reached as before.
//!
//! **On disk.** A value the storage tier keeps (`tier`) leaves an entry with
//! what finds its record, unaligned: the record's extent id (u32), its length
//! (u32) if that is 65,535 or more, which the header's u16 then says, and,
//! with OTHERS_RECORD, the key hash (u64) and database (u16) the record was
//! written for, when that is not this key (it was renamed or moved since).
//! Of a hash or a set with deadlines of its own, the first of them (u64, 0 for
//! none) comes last; of a JSON document, what it takes in memory (u32). The form
//! says the value's type and encoding, so that neither needs a read.
//!
//! **Time to live.** A key that has one keeps it in its entry: the time it
//! expires at, in milliseconds since the Unix epoch, and where the entry is
//! in its shard's list of the keys that have one (which is how expiry and
//! the `volatile-*` policies find them). A key without one pays nothing for
//! it. A read finds the time in the block it reads anyway.
//!
//! **Holders.** The table holds each entry once. A frozen snapshot, and
//! whatever else must read a key and its value once the shard is unlocked,
//! takes another hold ([`EntryRef`]); the block goes when the last hold
//! does. An entry the table lets go of while another holds it is memory
//! that deleting keys does not give back until that hold goes: it is
//! counted as such (`memory_use::NOT_COUNTED`), so that a write during a
//! snapshot does not evict key after key to no effect (#284; see
//! [`Entry::let_go`]). What a holder can read of a block (the key, the
//! value, the time to live) is never written while anybody but the table
//! holds it: a time to
//! live, or an inline string, is changed in place only when the table's is
//! the only hold, and otherwise in a new entry; a string of its own, only
//! when the entry is also its bytes' only holder. The position is the table's
//! own, written only with the shard locked for writing, and read by nothing
//! else. Compaction moves a block whole, and only when the table's is the
//! only hold.
//!
//! **Writes in place.** An inline string can be written over, grown or
//! shrunk in its own block when the new length keeps the block's size in
//! the same slab class: the block is freed by its size, which says its
//! class, so a length that would say another one needs a new block. The
//! slot's size hint does not change either: up to 2 KiB a class never
//! spans two counts of cache lines (its sizes are within one 16- or
//! 32-byte step, and lines are 64 bytes), and above, where a class is up
//! to 2.5 % of its size, the hint is past the 8 lines asked for ahead
//! ([`PREFETCH_LINES`]). A SET or SETBIT over a string of its own writes
//! its block in place the same way (`SharedBytes::write_in_place`,
//! `write_at_in_place`), the entry left as it is.
//!
//! **The access word is the exception.** When a key was last used, or how
//! often (Redis's `robj.lru`), is written in place with the shard locked
//! only for reading, and whoever holds the entry: it is an atomic word,
//! written with a relaxed store, and only when it changes. It is no part of
//! the key or the value, and no holder reads it: a frozen snapshot does not
//! save it. Two threads using one key at once may each write it, and one
//! write is then lost: a use not counted, which the policies, choosing from
//! a sample, can afford. A new entry for the same key (a write, a time to
//! live given or taken) starts from the old entry's word.

use std::alloc::Layout;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering, fence};

use super::on_disk::{DiskRef, Kind, OnDisk};
use super::shard_map::{StrRef, ValueRef};
use crate::shared_bytes::SharedBytes;
use crate::tier::{ExtentId, SegmentStore as _};
use crate::types::KiviDBValue;
use crate::value_slab;

#[repr(C)]
struct Header {
    word: AtomicU32,
    lru: AtomicU32,
    klen: u8,
    flags: u8,
    vlen: u16,
}

const HEADER: usize = std::mem::size_of::<Header>();
const _: () = assert!(HEADER == 12);

const FORM_SHIFT: u32 = 24;
/// The table let go of the entry while something else held it: its block
/// is counted as memory deleting keys would not give back
/// (`memory_use::NOT_COUNTED`), until its last hold goes.
const LEFT_HELD: u32 = 1 << 23;
/// With [`LEFT_HELD`]: so are its string's bytes, kept on their own.
const LEFT_HELD_BYTES: u32 = 1 << 22;
const HOLDERS: u32 = (1 << 22) - 1;
/// More holds than this and the process stops, as `Arc` does long before
/// its count could wrap into the flags.
const MAX_HOLDERS: u32 = 1 << 21;

/// A string whose bytes follow the key.
const INLINE: u32 = 1;
/// A `KiviDBValue` kept whole after the key.
const WHOLE: u32 = 2;
/// A value on disk: this, and the record's [`Kind`] added to it. Every form
/// from here up is one.
const ON_DISK: u32 = 16;
const _: () = assert!(ON_DISK + (Kind::ALL.len() as u32) <= 1 << (32 - FORM_SHIFT));

/// The key has a time to live: its position and expiry time follow the
/// header.
const HAS_TTL: u8 = 1;
/// The key is kept out of eviction (`BLESS SET key NO-EVICT`). A bit of the
/// flags byte every entry has: a key pays nothing for it. Part of the key,
/// as its time to live is: changed in place only while the table's is the
/// only hold, otherwise in a new entry ([`Entry::remade`]), so that a
/// frozen snapshot reads the mark it captured.
const BLESSED: u8 = 2;
/// The value is on disk, in a record written for another key or database:
/// which one follows the extent id.
const OTHERS_RECORD: u8 = 4;
/// What a time to live takes in an entry: the position, then the time.
const TTL_ROOM: usize = 12;
/// Where the position in the shard's list of keys with a time to live is.
const POS_AT: usize = HEADER;
/// Where the expiry time is: 8-aligned, as blocks are 16-aligned.
const EXPIRES_AT: usize = HEADER + 4;
const _: () = assert!(EXPIRES_AT.is_multiple_of(8) && POS_AT + 4 == EXPIRES_AT);
const _: () = assert!(EXPIRES_AT + 8 == HEADER + TTL_ROOM);

/// `klen` of a key of 255 bytes or more: its length is the u32 after the
/// header (and after the time to live, if there is one).
const LONG_KEY: u8 = u8::MAX;

/// Blocks are aligned to this; slab blocks are, and the system allocator's
/// are asked to be.
const ALIGN: usize = 16;

/// The longest entry a string's bytes are kept inline in. A longer string
/// has a block of its own (`SharedBytes`), in a slab up to
/// `value_slab::MAX_BLOCK`; the entry stays small.
pub const INLINE_MAX: usize = 4096;

/// Where a long key's length is, in an entry with (`ttl`) or without a time
/// to live.
#[inline(always)]
const fn long_len_at(ttl: bool) -> usize {
    HEADER + TTL_ROOM * ttl as usize
}

/// Where the key starts, for a key of `klen` bytes. Without a branch: it
/// is asked for on every lookup.
#[inline(always)]
const fn key_at(klen: usize, ttl: bool) -> usize {
    long_len_at(ttl) + 4 * (klen >= LONG_KEY as usize) as usize
}

/// Where a whole `KiviDBValue` goes, after a key of `klen` bytes.
#[inline]
const fn whole_at(klen: usize, ttl: bool) -> usize {
    (key_at(klen, ttl) + klen).next_multiple_of(8)
}

#[inline]
fn inline_size(klen: usize, vlen: usize, ttl: bool) -> usize {
    key_at(klen, ttl) + klen + vlen
}

#[inline]
fn whole_size(klen: usize, ttl: bool) -> usize {
    whole_at(klen, ttl) + std::mem::size_of::<KiviDBValue>()
}

/// The header's length of a record on disk that is this long or longer: the
/// length is the u32 after the extent id.
const LONG_RECORD: u16 = u16::MAX;
/// What says which key a record was written for: its hash, its database.
const RECORD_OF: usize = 8 + 2;

#[inline]
fn on_disk_size(klen: usize, long: bool, others: bool, kind: Kind, ttl: bool) -> usize {
    let after = 4 + 4 * long as usize + RECORD_OF * others as usize + kind.own_bytes();
    key_at(klen, ttl) + klen + after
}

/// Whether a string of `vlen` bytes under a key of `klen` is kept inline.
#[inline]
fn fits_inline(klen: usize, vlen: usize, ttl: bool) -> bool {
    vlen <= u16::MAX as usize && inline_size(klen, vlen, ttl) <= INLINE_MAX
}

fn allocate(size: usize) -> NonNull<u8> {
    match value_slab::class_of(size) {
        Some(class) => value_slab::alloc(class),
        None => {
            let layout = Layout::from_size_align(size, ALIGN).expect("an entry's layout");
            // SAFETY: the size is never zero: there is a header.
            match NonNull::new(unsafe { std::alloc::alloc(layout) }) {
                Some(at) => at,
                None => std::alloc::handle_alloc_error(layout),
            }
        }
    }
}

/// What a block of `size` bytes adds to `memory_use::allocated`: a slab's
/// block counts at its class's size.
fn allocated_size(size: usize) -> usize {
    value_slab::class_of(size).map_or(size, value_slab::block_size)
}

/// # Safety
/// `at` came from [`allocate`] of `size`, and is not used again.
unsafe fn deallocate(at: NonNull<u8>, size: usize) {
    match value_slab::class_of(size) {
        // SAFETY: as the caller promises.
        Some(class) => unsafe { value_slab::free(at, class) },
        None => unsafe {
            std::alloc::dealloc(
                at.as_ptr(),
                Layout::from_size_align(size, ALIGN).expect("an entry's layout"),
            )
        },
    }
}

/// An entry's address: what a slot holds. Copying it takes no hold; whoever
/// uses one has to know the entry lives (a shard lock, or a hold).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Entry(NonNull<Header>);

// SAFETY: an entry is shared only as described above, and what it holds
// (bytes, `KiviDBValue`) is `Send` and `Sync`.
unsafe impl Send for Entry {}
unsafe impl Sync for Entry {}

impl Entry {
    /// A new entry, with one hold: the caller's (the table's, once in it).
    /// `expires` is its time to live, as the time it ends at (milliseconds
    /// since the Unix epoch), if it has one.
    pub(super) fn new(key: &[u8], value: KiviDBValue, expires: Option<u64>) -> Entry {
        if let KiviDBValue::String(bytes) = &value
            && fits_inline(key.len(), bytes.len(), expires.is_some())
        {
            return Self::inline(key, bytes, expires);
        }
        let klen = key.len();
        let ttl = expires.is_some();
        let at = Self::begin(key, whole_size(klen, ttl), WHOLE, 0, expires);
        // SAFETY: the block has room for the value at `whole_at`, aligned
        // for it, and nothing else has the block yet.
        unsafe {
            (at.as_ptr() as *mut u8)
                .add(whole_at(klen, ttl))
                .cast::<KiviDBValue>()
                .write(value);
        }
        Entry(at)
    }

    /// A new entry for the string `bytes`: inline if it fits, else in a
    /// `SharedBytes` of its own.
    pub(super) fn string(key: &[u8], bytes: &[u8], expires: Option<u64>) -> Entry {
        if fits_inline(key.len(), bytes.len(), expires.is_some()) {
            Self::inline(key, bytes, expires)
        } else {
            Self::new(key, KiviDBValue::String(SharedBytes::from(bytes)), expires)
        }
    }

    fn inline(key: &[u8], bytes: &[u8], expires: Option<u64>) -> Entry {
        let klen = key.len();
        let ttl = expires.is_some();
        let at = Self::begin(
            key,
            inline_size(klen, bytes.len(), ttl),
            INLINE,
            bytes.len(),
            expires,
        );
        // SAFETY: the block has room for the bytes after the key.
        unsafe {
            std::ptr::copy_nonoverlapping(
                bytes.as_ptr(),
                (at.as_ptr() as *mut u8).add(key_at(klen, ttl) + klen),
                bytes.len(),
            );
        }
        Entry(at)
    }

    /// A new entry for a value that is on disk.
    pub(super) fn on_disk(key: &[u8], at: OnDisk, expires: Option<u64>) -> Entry {
        let klen = key.len();
        let ttl = expires.is_some();
        let long = at.len >= LONG_RECORD as u32;
        let size = on_disk_size(klen, long, at.record_of.is_some(), at.kind, ttl);
        let vlen = at.len.min(LONG_RECORD as u32) as usize;
        let block = Self::begin(key, size, ON_DISK + at.kind as u32, vlen, expires);
        // SAFETY: the block has room for all of it after the key, and
        // nothing else has the block yet.
        unsafe {
            let mut to = (block.as_ptr() as *mut u8).add(key_at(klen, ttl) + klen);
            to.cast::<u32>().write_unaligned(at.extent.0);
            to = to.add(4);
            if long {
                to.cast::<u32>().write_unaligned(at.len);
                to = to.add(4);
            }
            if let Some((hash, db)) = at.record_of {
                to.cast::<u64>().write_unaligned(hash);
                to.add(8).cast::<u16>().write_unaligned(db);
                to = to.add(RECORD_OF);
                let flags = std::ptr::addr_of_mut!((*block.as_ptr()).flags);
                flags.write(flags.read() | OTHERS_RECORD);
            }
            if at.kind.has_deadlines() {
                to.cast::<u64>().write_unaligned(at.due.unwrap_or(0));
            } else if at.kind == Kind::Json {
                to.cast::<u32>().write_unaligned(at.in_memory);
            }
        }
        Entry(block)
    }

    /// Where the value is, if it is on disk.
    #[inline]
    pub(super) fn disk(self) -> Option<OnDisk> {
        (self.form() >= ON_DISK).then(|| self.disk_at())
    }

    /// [`disk`](Self::disk) of an entry whose value is there. Out of the way
    /// of the lookups that find their value in memory.
    #[cold]
    #[inline(never)]
    pub(super) fn disk_at(self) -> OnDisk {
        let form = self.form();
        assert!(form >= ON_DISK, "an entry of form {form}");
        let header = self.header();
        // SAFETY: what `on_disk` wrote after the key, never written again.
        unsafe {
            let mut from = self.base().add(self.inline_at());
            let extent = ExtentId(from.cast::<u32>().read_unaligned());
            from = from.add(4);
            let len = if header.vlen == LONG_RECORD {
                let len = from.cast::<u32>().read_unaligned();
                from = from.add(4);
                len
            } else {
                header.vlen as u32
            };
            let record_of = (header.flags & OTHERS_RECORD != 0).then(|| {
                let of = (
                    from.cast::<u64>().read_unaligned(),
                    from.add(8).cast::<u16>().read_unaligned(),
                );
                from = from.add(RECORD_OF);
                of
            });
            let kind = Kind::ALL[(form - ON_DISK) as usize];
            let due = kind
                .has_deadlines()
                .then(|| from.cast::<u64>().read_unaligned())
                .filter(|due| *due != 0);
            let in_memory = match kind {
                Kind::Json => from.cast::<u32>().read_unaligned(),
                _ => 0,
            };
            OnDisk {
                extent,
                kind,
                len,
                record_of,
                due,
                in_memory,
            }
        }
    }

    /// A block of `size`, its header, time to live and key written.
    fn begin(
        key: &[u8],
        size: usize,
        form: u32,
        vlen: usize,
        expires: Option<u64>,
    ) -> NonNull<Header> {
        let klen = key.len();
        assert!(klen <= u32::MAX as usize, "a key of {klen} bytes");
        let ttl = expires.is_some();
        let at = allocate(size).cast::<Header>();
        // SAFETY: `size` covers the header, the time to live, the long key's
        // length and the key, and the block is 16-aligned and nobody else's.
        unsafe {
            at.as_ptr().write(Header {
                word: AtomicU32::new(1 | form << FORM_SHIFT),
                lru: AtomicU32::new(0),
                klen: klen.min(LONG_KEY as usize) as u8,
                flags: if ttl { HAS_TTL } else { 0 },
                vlen: vlen as u16,
            });
            let base = at.as_ptr() as *mut u8;
            if let Some(ms) = expires {
                base.add(POS_AT)
                    .cast::<AtomicU32>()
                    .write(AtomicU32::new(0));
                base.add(EXPIRES_AT).cast::<u64>().write(ms);
            }
            if klen >= LONG_KEY as usize {
                base.add(long_len_at(ttl))
                    .cast::<u32>()
                    .write_unaligned(klen as u32);
            }
            std::ptr::copy_nonoverlapping(key.as_ptr(), base.add(key_at(klen, ttl)), klen);
        }
        at
    }

    #[inline]
    fn header(&self) -> &Header {
        // SAFETY: the entry lives (see the type).
        unsafe { self.0.as_ref() }
    }

    #[inline]
    pub(super) fn base(self) -> *const u8 {
        self.0.as_ptr() as *const u8
    }

    #[inline]
    fn form(&self) -> u32 {
        self.header().word.load(Ordering::Relaxed) >> FORM_SHIFT
    }

    /// Whether the key has a time to live.
    #[inline(always)]
    pub(super) fn has_ttl(self) -> bool {
        self.header().flags & HAS_TTL != 0
    }

    /// Whether the key is kept out of eviction ([`BLESSED`]).
    #[inline]
    pub(super) fn blessed(self) -> bool {
        self.header().flags & BLESSED != 0
    }

    /// Mark the key as kept out of eviction, or not, in place.
    ///
    /// # Safety
    /// The caller holds the shard for writing, and the table's is the only
    /// hold (or the entry is new, and nobody else has it).
    pub(super) unsafe fn set_blessed(self, on: bool) {
        debug_assert!(self.holders() == 1);
        // SAFETY: as the caller promises; read and written through the
        // block's own pointer, with no reference to the header alive.
        unsafe {
            let flags = std::ptr::addr_of_mut!((*self.0.as_ptr()).flags);
            let was = flags.read();
            flags.write(if on { was | BLESSED } else { was & !BLESSED });
        }
    }

    /// A new entry written over this one's key goes on from it: its access
    /// word (a value written over keeps the count of an LFU policy, as in
    /// Redis), and its mark against eviction (Redis keeps it on the key
    /// whatever is written to it). A key that is not marked pays a test of
    /// the flag; the mark itself is set out of line.
    ///
    /// The new entry is the caller's alone.
    #[inline(always)]
    pub(super) fn goes_on_from(self, old: Entry) {
        self.set_access(old.access());
        if old.blessed() {
            self.marked_as_before();
        }
    }

    /// [`Entry::goes_on_from`] a marked key: the new entry marked too.
    #[cold]
    #[inline(never)]
    fn marked_as_before(self) {
        // SAFETY: the new entry is nobody else's yet.
        unsafe { self.set_blessed(true) };
    }

    #[inline(always)]
    fn klen(&self) -> usize {
        let short = self.header().klen;
        if short == LONG_KEY {
            // SAFETY: a long key's length follows the header and the time
            // to live.
            unsafe {
                self.base()
                    .add(long_len_at(self.has_ttl()))
                    .cast::<u32>()
                    .read_unaligned() as usize
            }
        } else {
            short as usize
        }
    }

    /// Whether the entry's key is `key`. A key of 8 to 16 bytes (most keys
    /// are) is compared as two words, without a call to `memcmp`.
    #[inline(always)]
    pub(super) fn has_key(self, key: &[u8]) -> bool {
        let mine = self.key();
        let n = key.len();
        if mine.len() != n {
            return false;
        }
        if (8..=16).contains(&n) {
            let word = |s: &[u8], at: usize| u64::from_ne_bytes(s[at..at + 8].try_into().unwrap());
            return word(mine, 0) == word(key, 0) && word(mine, n - 8) == word(key, n - 8);
        }
        mine == key
    }

    /// The key's bytes, for as long as the entry lives.
    #[inline(always)]
    pub(super) fn key<'a>(self) -> &'a [u8] {
        let klen = self.klen();
        // SAFETY: `klen` bytes of key at `key_at`, never written again.
        unsafe { std::slice::from_raw_parts(self.base().add(key_at(klen, self.has_ttl())), klen) }
    }

    /// The value, for as long as the entry lives.
    #[inline(always)]
    pub(super) fn value<'a>(self) -> ValueRef<'a> {
        self.value_or(Self::value_apart)
    }

    /// The value, for a command that needs it: one on disk is noted, to be
    /// read back before the command runs again (`promote`). The shard is
    /// locked.
    #[inline(always)]
    pub(super) fn wanted<'a>(self) -> ValueRef<'a> {
        self.value_or(Self::wanted_apart)
    }

    /// The value, by `apart` unless it is an inline string.
    #[inline(always)]
    fn value_or<'a>(self, apart: impl FnOnce(Self) -> ValueRef<'a>) -> ValueRef<'a> {
        let klen = self.klen();
        if self.form() == INLINE {
            let vlen = self.header().vlen as usize;
            // SAFETY: `vlen` bytes follow the key, written again only in
            // place: with the shard locked for writing, and no other hold.
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    self.base().add(key_at(klen, self.has_ttl()) + klen),
                    vlen,
                )
            };
            ValueRef::String(StrRef::bytes(bytes))
        } else {
            apart(self)
        }
    }

    /// [`value`](Self::value) of an entry that is not [`INLINE`]. One call,
    /// so that a lookup has one other way to its value: with two, the
    /// compiler put an inline string through the stack, for some 7
    /// instructions more in every `GET`.
    #[inline(never)]
    fn value_apart<'a>(self) -> ValueRef<'a> {
        if self.form() == WHOLE {
            ValueRef::from(self.whole())
        } else {
            ValueRef::OnDisk(DiskRef::new(self))
        }
    }

    /// [`wanted`](Self::wanted) of an entry that is not [`INLINE`]: as
    /// [`value_apart`](Self::value_apart).
    #[inline(never)]
    fn wanted_apart<'a>(self) -> ValueRef<'a> {
        #[cold]
        #[inline(never)]
        fn meet(entry: Entry) {
            // SAFETY: the shard is locked, so the entry lives.
            super::promote::meet(unsafe { EntryRef::new(entry) });
        }
        if self.form() == WHOLE {
            ValueRef::from(self.whole())
        } else {
            meet(self);
            ValueRef::OnDisk(DiskRef::new(self))
        }
    }

    /// The `KiviDBValue` of a [`WHOLE`] entry.
    #[inline(always)]
    fn whole<'a>(self) -> &'a KiviDBValue {
        debug_assert_eq!(self.form(), WHOLE);
        // SAFETY: a whole entry's value is at `whole_at`, aligned, and
        // lives as long as the entry.
        unsafe {
            &*self
                .base()
                .add(whole_at(self.klen(), self.has_ttl()))
                .cast::<KiviDBValue>()
        }
    }

    /// When the key's time to live ends, in milliseconds since the Unix
    /// epoch, if it has one.
    #[inline(always)]
    pub(super) fn expires(self) -> Option<u64> {
        if self.has_ttl() {
            // SAFETY: an entry with a time to live has its time at
            // `EXPIRES_AT`, aligned; it changes only as `set_expires` says.
            Some(unsafe { self.base().add(EXPIRES_AT).cast::<u64>().read() })
        } else {
            None
        }
    }

    /// Change the time to live the key has, in place.
    ///
    /// # Safety
    /// The entry has a time to live, the caller holds the shard for writing,
    /// and the table's is the only hold: nothing else reads the time.
    pub(super) unsafe fn set_expires(self, ms: u64) {
        debug_assert!(self.has_ttl() && self.holders() == 1);
        // SAFETY: as the caller promises.
        unsafe { (self.base().add(EXPIRES_AT) as *mut u64).write(ms) };
    }

    #[inline]
    fn pos_cell(&self) -> &AtomicU32 {
        debug_assert!(self.has_ttl());
        // SAFETY: an entry with a time to live has its position at
        // `POS_AT`, 4-aligned, made in `begin`.
        unsafe { &*self.base().add(POS_AT).cast::<AtomicU32>() }
    }

    /// Where the entry is in its shard's list of keys with a time to live.
    #[inline]
    pub(super) fn pos(self) -> usize {
        self.pos_cell().load(Ordering::Relaxed) as usize
    }

    /// Say where the entry is in its shard's list. The caller holds the
    /// shard for writing; the entry has a time to live.
    #[inline]
    pub(super) fn set_pos(self, pos: usize) {
        self.pos_cell().store(pos as u32, Ordering::Relaxed);
    }

    /// A new entry with the same key and value, and `expires` for its time
    /// to live: what changes whether a key has one, or changes it when the
    /// entry is held. One hold, the caller's; this entry is left as it was,
    /// and the new one has its access word and its mark against eviction.
    pub(super) fn remade(self, expires: Option<u64>) -> Entry {
        let new = match self.value() {
            ValueRef::String(bytes) if bytes.shared().is_none() => {
                Self::string(self.key(), bytes.as_bytes(), expires)
            }
            // The same record, whatever key it was written for.
            ValueRef::OnDisk(disk) => Self::on_disk(self.key(), disk.at(), expires),
            // Another handle on the same value: a collection is not copied.
            other => Self::new(self.key(), other.to_value(), expires),
        };
        new.goes_on_from(self);
        new
    }

    /// The access word: when the key was last used, or how often
    /// (`eviction::Access`). Zero in a new entry.
    #[inline(always)]
    pub(super) fn access(self) -> u32 {
        self.header().lru.load(Ordering::Relaxed)
    }

    /// Give the entry the access word `word`. The entry must live (the
    /// shard is locked, for reading is enough): see the module's note on
    /// the access word.
    #[inline(always)]
    pub(super) fn set_access(self, word: u32) {
        self.header().lru.store(word, Ordering::Relaxed);
    }

    /// The access word made over by `next`, and written only if that
    /// changes it: a key read many times in the same second leaves its line
    /// as it was, and does not take it from the other cores reading it.
    #[inline(always)]
    pub(super) fn touch(self, next: impl FnOnce(u32) -> u32) {
        let cell = &self.header().lru;
        let word = cell.load(Ordering::Relaxed);
        let new = next(word);
        if new != word {
            cell.store(new, Ordering::Relaxed);
        }
    }

    /// The length of the string, if it is kept inline.
    #[inline]
    pub(super) fn inline_len(self) -> Option<usize> {
        (self.form() == INLINE).then(|| self.header().vlen as usize)
    }

    /// Whether a string of `vlen` bytes can take this entry's value's place
    /// in its block: the value is an inline string, the table's is the only
    /// hold, and the block's size stays in its slab class (see the module);
    /// or the value is a string of its own whose only holder is this entry,
    /// and its block's size stays in its class (the system allocator's
    /// block: its length stays). Whether the key has a time to live stays as
    /// it is.
    #[inline]
    pub(super) fn fits_in_place(self, vlen: usize) -> bool {
        if self.form() != INLINE {
            return self.form() == WHOLE && self.own_fits_in_place(vlen);
        }
        if self.holders() != 1 {
            return false;
        }
        let klen = self.klen();
        let ttl = self.has_ttl();
        let now = inline_size(klen, self.header().vlen as usize, ttl);
        // An inline entry is in a slab: its class is never `None`.
        value_slab::class_of(inline_size(klen, vlen, ttl)) == value_slab::class_of(now)
    }

    /// [`fits_in_place`](Self::fits_in_place) of a [`WHOLE`] entry: out of
    /// the inline string's way, which every SET of a short value takes.
    #[inline(never)]
    fn own_fits_in_place(self, vlen: usize) -> bool {
        self.holders() == 1
            && matches!(self.whole(), KiviDBValue::String(b) if b.is_unique() && b.fits(vlen))
    }

    /// Where an inline string's bytes start.
    #[inline]
    fn inline_at(self) -> usize {
        key_at(self.klen(), self.has_ttl()) + self.klen()
    }

    /// The string made `bytes`, in this block, or in its own block if it has
    /// one.
    ///
    /// # Safety
    /// The caller holds the shard for writing, and `fits_in_place(bytes.len())`.
    pub(super) unsafe fn write_in_place(self, bytes: &[u8]) {
        debug_assert!(self.fits_in_place(bytes.len()));
        if self.form() == WHOLE {
            // SAFETY: as this function's.
            return unsafe { self.write_own_in_place(bytes) };
        }
        // SAFETY: nothing but the table holds the entry and the shard is
        // locked for writing: nothing reads the bytes or the length while
        // they change, and the block has room up to its class's size.
        unsafe {
            let base = self.0.as_ptr() as *mut u8;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), base.add(self.inline_at()), bytes.len());
            self.set_vlen(bytes.len());
        }
    }

    /// [`write_in_place`](Self::write_in_place) of a [`WHOLE`] entry's
    /// string of its own.
    ///
    /// # Safety
    /// As `write_in_place`'s.
    #[inline(never)]
    unsafe fn write_own_in_place(self, bytes: &[u8]) {
        if let KiviDBValue::String(b) = self.whole() {
            // SAFETY: `fits_in_place`: the entry is the bytes' only holder,
            // the table the entry's, and the shard is locked for writing.
            unsafe { b.write_in_place(bytes) };
        }
    }

    /// `patch` written over the string from `offset`, which may be past its
    /// end: the gap is filled with zero bytes. The string grows to reach the
    /// patch's end, and never shrinks. In this block, or in the string's own.
    ///
    /// # Safety
    /// As [`Entry::write_in_place`], for the string's length after it:
    /// `fits_in_place(max(len, offset + patch.len()))`. `patch` is not in the
    /// block written.
    pub(super) unsafe fn write_at_in_place(self, offset: usize, patch: &[u8]) {
        if self.form() == WHOLE {
            // SAFETY: as this function's.
            return unsafe { self.write_own_at_in_place(offset, patch) };
        }
        let vlen = self.header().vlen as usize;
        let len = vlen.max(offset + patch.len());
        debug_assert!(self.fits_in_place(len));
        // SAFETY: as in `write_in_place`.
        unsafe {
            let at = (self.0.as_ptr() as *mut u8).add(self.inline_at());
            crate::shared_bytes::write_at(at, vlen, offset, patch);
            self.set_vlen(len);
        }
    }

    /// [`write_at_in_place`](Self::write_at_in_place) of a [`WHOLE`]
    /// entry's string of its own.
    ///
    /// # Safety
    /// As `write_at_in_place`'s.
    #[inline(never)]
    unsafe fn write_own_at_in_place(self, offset: usize, patch: &[u8]) {
        if let KiviDBValue::String(b) = self.whole() {
            // SAFETY: as in `write_own_in_place`.
            unsafe { b.write_at_in_place(offset, patch) };
        }
    }

    /// A new entry for the string `old` with `patch` written from `offset`,
    /// as [`write_at_in_place`](Self::write_at_in_place) leaves it: `old` is
    /// copied once, into the entry if the result fits, else into bytes of
    /// its own.
    pub(super) fn string_written_at(
        key: &[u8],
        old: &[u8],
        offset: usize,
        patch: &[u8],
        expires: Option<u64>,
    ) -> Entry {
        let klen = key.len();
        let ttl = expires.is_some();
        let len = old.len().max(offset.saturating_add(patch.len()));
        if !fits_inline(klen, len, ttl) {
            let bytes = SharedBytes::written_at(old, offset, patch);
            return Self::new(key, KiviDBValue::String(bytes), expires);
        }
        let at = Self::begin(key, inline_size(klen, len, ttl), INLINE, len, expires);
        // SAFETY: the block has room for `len` bytes after the key, and
        // nothing else has it yet; `old` and `write_at` initialize them all.
        unsafe {
            let to = (at.as_ptr() as *mut u8).add(key_at(klen, ttl) + klen);
            std::ptr::copy_nonoverlapping(old.as_ptr(), to, old.len());
            crate::shared_bytes::write_at(to, old.len(), offset, patch);
        }
        Entry(at)
    }

    /// A new entry for the string `old` with `gap` zero bytes and then
    /// `extra` after it: copied once, into the entry if it fits, else into
    /// bytes of their own with the room an append leaves
    /// (`SharedBytes::appended`).
    pub(super) fn string_appended(
        key: &[u8],
        old: &[u8],
        gap: usize,
        extra: &[u8],
        expires: Option<u64>,
    ) -> Entry {
        let len = old.len().saturating_add(gap).saturating_add(extra.len());
        if fits_inline(key.len(), len, expires.is_some()) {
            return Self::string_written_at(key, old, old.len() + gap, extra, expires);
        }
        let bytes = SharedBytes::appended(old, gap, extra);
        Self::new(key, KiviDBValue::String(bytes), expires)
    }

    /// `gap` zero bytes and then `extra` added to the end of the string of
    /// its own this entry holds, if the table's is the only hold of the
    /// entry and the entry the only holder of the bytes: in their block, or
    /// in the block `SharedBytes::append` grows or makes for them (the
    /// entry stays where it is, its value pointing to the bytes wherever
    /// they are). Returns whether it was, and if so whether the bytes
    /// stayed where they were; `None` leaves everything as it was.
    ///
    /// # Safety
    /// The caller holds the shard for writing, the table holds the entry,
    /// and the string's length after it is at most `shared_bytes::MAX_LEN`.
    pub(super) unsafe fn append_own(self, gap: usize, extra: &[u8]) -> Option<bool> {
        // Both counts read through the shared view first: on the copy path
        // (`None`) no `&mut` to the value is ever made, while the caller
        // still borrows its bytes.
        if self.form() != WHOLE || self.holders() != 1 {
            return None;
        }
        // Every new holder of the bytes starts from one that exists, and
        // this entry is the only one: none can start before this ends.
        if !matches!(self.whole(), KiviDBValue::String(bytes) if bytes.is_unique()) {
            return None;
        }
        // SAFETY: the only hold is the table's and the shard is locked for
        // writing: nothing else reads the value, or can reach it, while it
        // changes (as in `relocate`).
        let value = unsafe {
            &mut *(self.base().add(whole_at(self.klen(), self.has_ttl())) as *mut KiviDBValue)
        };
        let KiviDBValue::String(bytes) = value else {
            unreachable!("a string, as read just above")
        };
        // SAFETY: the bytes' only holder, out of everybody else's reach, and
        // nothing keeps their address: a reply copies them or holds them
        // (`big_reply`), and whatever keeps them holds them.
        Some(unsafe { bytes.append(gap, extra) })
    }

    /// # Safety
    /// As [`Entry::write_in_place`]: nobody else reads the header.
    #[inline]
    unsafe fn set_vlen(self, vlen: usize) {
        debug_assert!(vlen <= u16::MAX as usize);
        // SAFETY: as the caller promises; written through the block's own
        // pointer, with no reference to the header alive.
        unsafe { std::ptr::addr_of_mut!((*self.0.as_ptr()).vlen).write(vlen as u16) };
    }

    /// The block's size.
    #[inline]
    pub(super) fn size(self) -> usize {
        let klen = self.klen();
        let ttl = self.has_ttl();
        if self.form() == INLINE {
            inline_size(klen, self.header().vlen as usize, ttl)
        } else if self.form() == WHOLE {
            whole_size(klen, ttl)
        } else {
            let header = self.header();
            let others = header.flags & OTHERS_RECORD != 0;
            let kind = Kind::ALL[(self.form() - ON_DISK) as usize];
            on_disk_size(klen, header.vlen == LONG_RECORD, others, kind, ttl)
        }
    }

    /// What the entry's block adds to `memory_use::allocated`: a slab's
    /// block at its class's size.
    pub(super) fn block_bytes(self) -> usize {
        allocated_size(self.size())
    }

    #[inline]
    pub(super) fn holders(self) -> u32 {
        self.header().word.load(Ordering::Acquire) & HOLDERS
    }

    /// One more hold. The entry must live: the caller holds the shard, or a
    /// hold of its own.
    #[inline]
    pub(super) fn retain(self) {
        let before = self.header().word.fetch_add(1, Ordering::Relaxed) & HOLDERS;
        if before >= MAX_HOLDERS {
            std::process::abort();
        }
    }

    /// Let go of one hold; the last frees the entry and its value.
    ///
    /// # Safety
    /// The caller has a hold, and does not use the entry again.
    pub(super) unsafe fn release(self) {
        let before = self.header().word.fetch_sub(1, Ordering::Release);
        if before & HOLDERS != 1 {
            return;
        }
        // What the other holders did with the entry comes before it goes.
        fence(Ordering::Acquire);
        if before & LEFT_HELD != 0 {
            self.counted_again(before & LEFT_HELD_BYTES != 0);
        }
        let size = self.size();
        if self.form() == WHOLE {
            // SAFETY: the last hold: nothing reads the value any more.
            unsafe {
                std::ptr::drop_in_place(
                    self.base().add(whole_at(self.klen(), self.has_ttl())) as *mut KiviDBValue
                )
            };
        }
        // SAFETY: the block came from `allocate(size)`.
        unsafe { deallocate(self.0.cast(), size) };
    }

    /// The key has gone, or has another value: if its value was on disk,
    /// nothing names the record any more. Not called for an entry made anew
    /// ([`Entry::remade`]), whose record the new one names, nor by a frozen
    /// snapshot's hold: once for each record.
    #[inline]
    pub(super) fn release_record(self) {
        #[cold]
        #[inline(never)]
        fn release(at: OnDisk) {
            crate::tier::store()
                .expect("a value on disk, and no store")
                .release(at.extent, at.len);
        }
        if let Some(at) = self.disk() {
            release(at);
        }
    }

    /// Let go of the table's hold: [`Entry::release`], and if something
    /// else holds the entry (a frozen snapshot), what it keeps alive is
    /// counted as memory deleting keys does not give back until it lets go
    /// too (#284).
    ///
    /// Nothing takes a new hold on an entry the table has let go of (holds
    /// are taken from the table, with the shard locked), so a count of one
    /// read here is the table's alone, and stays so.
    ///
    /// # Safety
    /// The caller has the table's hold, and does not use the entry again.
    #[inline]
    pub(super) unsafe fn let_go(self) {
        if self.held_by_others() {
            self.left_held(true);
        }
        // SAFETY: as the caller promises.
        unsafe { self.release() };
    }

    /// Whether anything holds the entry besides the table, which is letting go
    /// of it, or moving it. Not what is kept of a value read back from disk (`clean`): that
    /// goes with it, now.
    #[inline]
    fn held_by_others(self) -> bool {
        #[cold]
        #[inline(never)]
        fn by_others(entry: Entry) -> bool {
            super::clean::forget(entry);
            entry.holders() != 1
        }
        self.header().word.load(Ordering::Relaxed) & HOLDERS != 1 && by_others(self)
    }

    /// The table is letting go of the entry while another holds it: count
    /// what the entry keeps alive as not to be evicted for, and say so in
    /// the entry, for its last hold to take back ([`Entry::release`]). With
    /// `bytes`, a string's bytes kept on their own are counted too, if the
    /// entry is all that has them now (nothing gets another handle on them
    /// from an entry the table has let go of).
    ///
    /// Counted and marked before the table's hold goes: the last hold may go
    /// on another thread at any moment after that.
    #[cold]
    #[inline(never)]
    fn left_held(self, bytes: bool) {
        // A test that has a snapshot's hold counted, as before #284: memory
        // evicting keys does not give back, for eviction to stop at.
        if crate::aof::test_behaves_as_before("snapshot-held-counted") {
            return;
        }
        let bytes = bytes && self.string_bytes().is_some_and(SharedBytes::is_unique);
        crate::memory_use::not_counted_add(self.held_size(bytes));
        let flags = LEFT_HELD | if bytes { LEFT_HELD_BYTES } else { 0 };
        self.header().word.fetch_or(flags, Ordering::Relaxed);
    }

    /// The last hold of an entry the table let go of while held is going:
    /// what [`Entry::left_held`] counted is counted again.
    #[cold]
    #[inline(never)]
    fn counted_again(self, bytes: bool) {
        crate::memory_use::counted_again(self.held_size(bytes));
    }

    /// A string's bytes kept on their own, not inline.
    fn string_bytes<'a>(self) -> Option<&'a SharedBytes> {
        if self.form() != WHOLE {
            return None;
        }
        match self.whole() {
            KiviDBValue::String(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// What the entry keeps allocated, as the allocator counts it: its
    /// block, and with `bytes` its string's. The same at the first hold's
    /// going as at the last: none of it changes while the entry is held.
    fn held_size(self, bytes: bool) -> usize {
        let own = match self.string_bytes() {
            Some(b) if bytes => allocated_size(b.heap_size()),
            _ => 0,
        };
        allocated_size(self.size()) + own
    }

    /// The value, owned, and the table's hold given up. A string kept
    /// inline is copied out; anything else is another handle on it.
    /// `kept`: the value lives on (under another key), rather than being
    /// taken to be freed, so whatever else holds the entry keeps only its
    /// block alive, not the value too.
    ///
    /// # Safety
    /// The caller has the table's hold, and does not use the entry again.
    pub(super) unsafe fn into_value(self, kept: bool) -> KiviDBValue {
        // Before the value has another handle: whether the entry is all
        // that has a string's bytes.
        if self.held_by_others() {
            self.left_held(!kept);
        }
        let value = self.value().to_value();
        // SAFETY: as the caller promises.
        unsafe { self.release() };
        value
    }

    /// Move the entry, or its string's bytes, out of a slab compaction is
    /// emptying (`regions` is `value_slab::regions_snapshot`), if the table's
    /// is its only hold. Returns the new entry to put in its slot, if the
    /// entry moved, and what was left behind, to free with the shard
    /// unlocked.
    ///
    /// # Safety
    /// The caller holds the shard for writing, and the table holds the entry.
    pub(super) unsafe fn relocate(self, regions: &[usize]) -> Relocation {
        let size = self.size();
        let entry_moves =
            value_slab::class_of(size).is_some() && value_slab::is_evacuating(self.base(), regions);
        let bytes_move = self.form() == WHOLE
            && matches!(self.whole(), KiviDBValue::String(b)
                if value_slab::is_evacuating(b.block(), regions));
        if !entry_moves && !bytes_move {
            return Relocation::Stays;
        }
        // What is kept of a value read back goes: it would be in the way for as
        // long as the value does not change.
        if self.held_by_others() {
            return Relocation::Held;
        }
        if entry_moves {
            let to = allocate(size);
            // SAFETY: the only hold is the table's, and the shard is held
            // for writing: nothing reads the block while it is copied, and
            // nothing but the slot (and the shard's list of keys with a time
            // to live, which the caller fixes) knows where it is. The copy
            // is the value's move; the old block is freed without dropping
            // it.
            unsafe { std::ptr::copy_nonoverlapping(self.base(), to.as_ptr(), size) };
            return Relocation::Moved(Moving {
                to: Entry(to.cast()),
                from: self.0.cast(),
                size,
            });
        }
        // SAFETY: as above, nothing else reads the value.
        let value = unsafe {
            &mut *(self.base().add(whole_at(self.klen(), self.has_ttl())) as *mut KiviDBValue)
        };
        match value {
            KiviDBValue::String(bytes) => match bytes.relocate(regions) {
                Some(old) => Relocation::BytesMoved(old),
                None => Relocation::Held,
            },
            _ => Relocation::Stays,
        }
    }
}

/// What [`Entry::relocate`] did.
pub(super) enum Relocation {
    Stays,
    Held,
    /// The entry is copied; the store is to point to the copy.
    Moved(Moving),
    /// The entry stayed; its string's bytes moved, and this is the old block.
    BytesMoved(SharedBytes),
}

/// An entry copied by compaction that the store does not point to yet.
/// Dropped before [`Moving::done`], as when a panic unwinds, it frees the
/// copy and leaves the old block, which the store still points to.
pub(super) struct Moving {
    to: Entry,
    from: NonNull<u8>,
    size: usize,
}

impl Moving {
    /// The copy.
    pub(super) fn to(&self) -> Entry {
        self.to
    }

    /// The store points to the copy now: the old block is what is left.
    pub(super) fn done(self) -> Left {
        let moving = std::mem::ManuallyDrop::new(self);
        Left(moving.from, moving.size)
    }
}

impl Drop for Moving {
    fn drop(&mut self) {
        // SAFETY: nothing points to the copy; its value is still the old
        // block's, so it is freed without being dropped.
        unsafe { deallocate(self.to.0.cast(), self.size) };
    }
}

/// An entry's block left behind by compaction, freed when dropped.
pub struct Left(NonNull<u8>, usize);

impl Left {
    /// The size of the block left.
    pub fn size(&self) -> usize {
        self.1
    }
}

// SAFETY: nothing but this knows the block.
unsafe impl Send for Left {}

impl Drop for Left {
    fn drop(&mut self) {
        // SAFETY: the block was an entry's, copied elsewhere; its value
        // moved with the copy.
        unsafe { deallocate(self.0, self.1) };
    }
}

/// A hold on an entry: its key, value and time to live can be read with no
/// shard locked, and none of them changes while it is held. What a frozen
/// snapshot keeps of a string.
pub struct EntryRef(Entry);

impl EntryRef {
    /// # Safety
    /// The entry lives: the caller holds its shard.
    pub(super) unsafe fn new(entry: Entry) -> Self {
        entry.retain();
        EntryRef(entry)
    }

    pub fn key(&self) -> &[u8] {
        self.0.key()
    }

    pub fn value(&self) -> ValueRef<'_> {
        self.0.value()
    }

    /// When the key's time to live ended, as it was when this was taken:
    /// milliseconds since the Unix epoch.
    pub fn expires(&self) -> Option<u64> {
        self.0.expires()
    }

    /// Whether the key was kept out of eviction when this was taken.
    pub fn blessed(&self) -> bool {
        self.0.blessed()
    }

    /// Where the value is, if it is on disk.
    pub fn disk(&self) -> Option<OnDisk> {
        self.0.disk()
    }

    /// The entry, as a number: no other has it while this holds it.
    pub fn id(&self) -> usize {
        self.0.base() as usize
    }

    /// Whether `entry` is this one.
    pub(super) fn is(&self, entry: Entry) -> bool {
        self.0 == entry
    }
}

impl Clone for EntryRef {
    fn clone(&self) -> Self {
        self.0.retain();
        EntryRef(self.0)
    }
}

impl Drop for EntryRef {
    fn drop(&mut self) {
        // SAFETY: this is a hold.
        unsafe { self.0.release() };
    }
}

/// An entry the table has let go of: a key's value as it was replaced or
/// removed. Its value can be read, or taken; it is freed when dropped (with
/// the shard unlocked, ideally: freeing is the allocator's time).
pub struct Taken(Entry);

impl Taken {
    /// Whether the value is a string kept in the entry itself, freed with
    /// it at once.
    #[inline]
    pub fn is_inline(&self) -> bool {
        self.0.form() == INLINE
    }

    /// # Safety
    /// The caller gives this the table's hold.
    pub(super) unsafe fn new(entry: Entry) -> Self {
        Taken(entry)
    }

    pub fn key(&self) -> &[u8] {
        self.0.key()
    }

    pub fn value(&self) -> ValueRef<'_> {
        self.0.value()
    }

    /// When the key's time to live ended, if it had one.
    pub fn expires(&self) -> Option<u64> {
        self.0.expires()
    }

    /// Whether the key was kept out of eviction.
    pub fn blessed(&self) -> bool {
        self.0.blessed()
    }

    /// Whether the entry's block is in a slab compaction is emptying.
    pub(super) fn is_evacuating(&self, regions: &[usize]) -> bool {
        value_slab::class_of(self.0.size()).is_some()
            && value_slab::is_evacuating(self.0.base(), regions)
    }

    /// Where the value is, if it is on disk.
    pub(super) fn on_disk(&self) -> Option<OnDisk> {
        self.0.disk()
    }

    /// Where the value is, if it is on disk: the record is the caller's, to
    /// give to another key or to release. The entry back if it is not.
    pub fn into_on_disk(self) -> Result<OnDisk, Taken> {
        let Some(at) = self.0.disk() else {
            return Err(self);
        };
        let entry = self.into_entry();
        // SAFETY: the hold was this one's: the table's, given up.
        unsafe { entry.let_go() };
        Ok(at)
    }

    /// The same key with its value where `moved` says, if it is on disk: for
    /// a key that goes to another database, whose record says which it was
    /// written for. Everything else of the key goes with it.
    pub fn with_record(self, moved: impl FnOnce(OnDisk) -> OnDisk) -> Taken {
        let Some(at) = self.0.disk() else {
            return self;
        };
        let new = Entry::on_disk(self.0.key(), moved(at), self.0.expires());
        new.goes_on_from(self.0);
        let old = self.into_entry();
        // SAFETY: as in `into_on_disk`; the new entry names the record.
        unsafe { old.let_go() };
        Taken(new)
    }

    /// The entry, and with it the hold this had: for the table to take it
    /// back (`ShardMap::put_back`).
    pub(super) fn into_entry(self) -> Entry {
        let entry = self.0;
        std::mem::forget(self);
        entry
    }

    /// About how much memory the entry takes: its block, and a string's
    /// bytes kept on their own (a collection's are not reckoned).
    pub fn footprint(&self) -> usize {
        self.0.held_size(true)
    }

    /// The value, owned, to keep (under another key, say). Not of a value on
    /// disk: [`into_on_disk`](Self::into_on_disk) takes that first.
    pub fn into_value(self) -> KiviDBValue {
        let entry = self.0;
        std::mem::forget(self);
        // SAFETY: the hold was this one's.
        unsafe { entry.into_value(true) }
    }

    /// The value, owned, to be freed: what `UNLINK` hands to be freed in
    /// the background. Unlike [`Taken::into_value`], what a frozen snapshot
    /// still holds of the entry is all counted as memory deleting keys does
    /// not give back, as when it is dropped. A value on disk leaves an empty
    /// string to free: its record is released here.
    pub fn into_value_to_free(self) -> KiviDBValue {
        if self.0.disk().is_some() {
            return KiviDBValue::String(SharedBytes::from(&b""[..]));
        }
        let entry = self.0;
        std::mem::forget(self);
        // SAFETY: the hold was this one's.
        unsafe { entry.into_value(false) }
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        self.0.release_record();
        // SAFETY: the hold is this one's: the table's, given up.
        unsafe { self.0.let_go() };
    }
}

/// What a bucket holds: the entry's address in the low 48 bits, and in the
/// top 16 a 12-bit fragment of the key's hash and a 4-bit hint of the
/// entry's size.
///
/// The fragment is compared before the entry is touched. hashbrown's 7-bit
/// tag lets one probed key in 128 through by chance, and each of those
/// was a visit to an entry somewhere in the whole dataset; with the fragment,
/// one in half a million is. When the fragment matches, the entry's first
/// lines are asked for at once, the hint saying how many: a large value's
/// copy otherwise waits for the header's line before the rest is asked for.
#[derive(Clone, Copy)]
pub(super) struct Slot(u64);

const ADDRESS_BITS: u32 = 48;
const ADDRESS: u64 = (1 << ADDRESS_BITS) - 1;
/// Cache lines for each size hint.
const HINT_LINES: [u8; 16] = [1, 1, 2, 3, 4, 5, 6, 8, 10, 12, 16, 20, 24, 32, 48, 64];
/// The most lines asked for ahead: past these the hardware's own prefetcher
/// has seen the stream.
pub(super) const PREFETCH_LINES: usize = 8;

impl Slot {
    /// A slot that is no entry's: what an array of slots is filled with
    /// before the places are taken. Never turned into an entry.
    pub(super) const NONE: Slot = Slot(0);

    #[inline]
    pub(super) fn fragment(hash: u64) -> u64 {
        // Bits hashbrown uses for neither the bucket (the low bits) nor its
        // tag (the top seven).
        (hash >> 32) & 0xfff
    }

    pub(super) fn new(entry: Entry, hash: u64) -> Slot {
        // The address is exposed: the slot holds it as a number, and
        // `entry` turns it back into a pointer to the same block.
        let at = entry.0.as_ptr().expose_provenance() as u64;
        // Every address user space is given without asking for a high one
        // is below 2^47 (x86-64) or 2^48 (arm64), on Linux, Windows and
        // macOS alike.
        assert_eq!(at & !ADDRESS, 0, "an entry above 2^48");
        let lines = entry.size().div_ceil(64);
        let hint = HINT_LINES
            .iter()
            .position(|&l| l as usize >= lines)
            .unwrap_or(15) as u64;
        Slot(at | Self::fragment(hash) << 52 | hint << ADDRESS_BITS)
    }

    /// The same slot for the entry moved to `to` (by compaction): the
    /// fragment and the hint stay.
    #[inline]
    pub(super) fn moved_to(self, to: Entry) -> Slot {
        let at = to.0.as_ptr().expose_provenance() as u64;
        assert_eq!(at & !ADDRESS, 0, "an entry above 2^48");
        Slot(self.0 & !ADDRESS | at)
    }

    /// The slot's bits, for tests that check one is unchanged.
    #[cfg(test)]
    pub(super) fn raw(self) -> u64 {
        self.0
    }

    /// The fragment of this slot's key's hash, as a hash that has it: what
    /// a slot for another entry of the same key is made with.
    #[inline]
    pub(super) fn hash_part(self) -> u64 {
        (self.0 >> 52) << 32
    }

    /// Where this slot's key comes in a scan of its table: the fragment of
    /// its hash, below `SCAN_POSITIONS`. Read from the slot alone, without
    /// a visit to the entry, and the key's for as long as it is in the
    /// table: the table growing or shrinking moves the slot, not this.
    #[inline(always)]
    pub(super) fn scan_position(self) -> usize {
        (self.0 >> 52) as usize
    }

    #[inline(always)]
    pub(super) fn entry(self) -> Entry {
        // SAFETY: made from an entry's address, never zero.
        Entry(unsafe {
            NonNull::new_unchecked(std::ptr::with_exposed_provenance_mut::<Header>(
                (self.0 & ADDRESS) as usize,
            ))
        })
    }

    /// Whether this can be the entry of a key whose hash is `hash`; if it
    /// can, its first lines are asked for.
    #[inline(always)]
    pub(super) fn may_be(self, hash: u64) -> bool {
        if self.0 >> 52 != Self::fragment(hash) {
            return false;
        }
        let lines = HINT_LINES[((self.0 >> ADDRESS_BITS) & 0xf) as usize] as usize;
        prefetch((self.0 & ADDRESS) as *const u8, lines.min(PREFETCH_LINES));
        true
    }
}

impl Slot {
    /// Ask for the entry's first lines, as many as the hint says (up to
    /// [`PREFETCH_LINES`]): for a walk over buckets that will read them.
    #[inline(always)]
    pub(super) fn prefetch(self) {
        let lines = HINT_LINES[((self.0 >> ADDRESS_BITS) & 0xf) as usize] as usize;
        prefetch((self.0 & ADDRESS) as *const u8, lines.min(PREFETCH_LINES));
    }

    /// Ask for the entry's first line only.
    #[inline(always)]
    pub(super) fn prefetch_header(self) {
        prefetch((self.0 & ADDRESS) as *const u8, 1);
    }

    /// Ask for the lines the entry's header and the start of its key are
    /// in: the key starts at most 28 bytes in (a time to live and a long
    /// key's length before it), so the line 32 bytes in is the next one
    /// only when the key may start there. What a walk that matches keys
    /// reads of each entry (`ShardMap::scan`).
    #[inline(always)]
    pub(super) fn prefetch_key(self) {
        let at = (self.0 & ADDRESS) as *const u8;
        prefetch(at, 1);
        prefetch(at.wrapping_add(32), 1);
    }
}

/// Ask for `lines` cache lines from `at`. A hint: nothing is read.
#[inline(always)]
fn prefetch(at: *const u8, lines: usize) {
    #[cfg(all(target_arch = "x86_64", not(miri)))]
    for line in 0..lines {
        // SAFETY: a prefetch reads nothing and faults on nothing.
        unsafe {
            std::arch::x86_64::_mm_prefetch(
                at.wrapping_add(line * 64) as *const i8,
                std::arch::x86_64::_MM_HINT_T0,
            )
        };
    }
    #[cfg(all(target_arch = "aarch64", not(miri)))]
    for line in 0..lines {
        // SAFETY: as above.
        unsafe {
            std::arch::asm!(
                "prfm pldl1keep, [{0}]",
                in(reg) at.wrapping_add(line * 64),
                options(nostack, readonly, preserves_flags)
            )
        };
    }
    #[cfg(any(miri, not(any(target_arch = "x86_64", target_arch = "aarch64"))))]
    let _ = (at, lines);
}

/// Ask for the line of an entry its time to live is in: what a pass over a
/// shard's keys with one reads of each.
#[inline(always)]
pub(super) fn prefetch_expiry(entry: Entry) {
    prefetch(entry.base().wrapping_add(EXPIRES_AT), 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "above 2^48")]
    fn a_slot_refuses_an_address_past_48_bits() {
        // Refused before the entry is looked at: the address is never read.
        let far = Entry(NonNull::new(std::ptr::without_provenance_mut::<Header>(1 << 50)).unwrap());
        let _ = Slot::new(far, 0);
    }

    #[test]
    fn a_slot_keeps_its_entry_fragment_and_hint() {
        for (klen, vlen) in [(1, 0), (15, 100), (15, 1000), (300, 3000), (15, 70_000)] {
            for ttl in [None, Some(1_700_000_000_000)] {
                let key = vec![b'k'; klen];
                let entry = Entry::string(&key, &vec![7u8; vlen], ttl);
                let hash = 0xabc_u64 << 32 | 0x1234_5678;
                let slot = Slot::new(entry, hash);
                assert!(slot.entry() == entry);
                assert!(slot.may_be(hash));
                assert!(slot.may_be(slot.hash_part()));
                assert!(!slot.may_be(hash ^ 1 << 40));
                // The low bits are not the fragment's: hashbrown's index.
                assert!(slot.may_be(hash ^ 0xffff));
                let lines = HINT_LINES[((slot.0 >> ADDRESS_BITS) & 0xf) as usize] as usize;
                let need = entry.size().div_ceil(64);
                assert!(lines >= need.min(64), "{lines} lines for {need}");
                let moved = Entry::string(&key, &vec![7u8; vlen], ttl);
                let again = slot.moved_to(moved);
                assert!(again.entry() == moved);
                assert_eq!(again.0 >> ADDRESS_BITS, slot.0 >> ADDRESS_BITS);
                // SAFETY: each made here with one hold, used no more.
                unsafe {
                    entry.release();
                    moved.release();
                }
            }
        }
    }

    #[test]
    fn an_entry_keeps_where_its_value_on_disk_is() {
        for klen in [1, 16, 254, 255, 300] {
            let key = vec![b'k'; klen];
            for (n, kind) in Kind::ALL.into_iter().enumerate() {
                assert_eq!(kind as usize, n);
                for len in [0, 1, 65_534, 65_535, 65_536, u32::MAX] {
                    for record_of in [None, Some((0x0123_4567_89ab_cdef, 15))] {
                        for ttl in [None, Some(1_700_000_000_000)] {
                            let at = OnDisk {
                                extent: ExtentId(0xfedc_ba98),
                                kind,
                                len,
                                record_of,
                                // With a time to live and without.
                                due: ttl.filter(|_| kind.has_deadlines()),
                                in_memory: if kind == Kind::Json { 0x89ab_cdef } else { 0 },
                            };
                            let entry = Entry::on_disk(&key, at, ttl);
                            let size = 12
                                + if ttl.is_some() { 12 } else { 0 }
                                + if klen > 254 { 4 } else { 0 }
                                + klen
                                + 4
                                + if len > 65_534 { 4 } else { 0 }
                                + if record_of.is_some() { 10 } else { 0 }
                                + match kind {
                                    Kind::HashEx | Kind::SetEx => 8,
                                    Kind::Json => 4,
                                    _ => 0,
                                };
                            assert_eq!(entry.size(), size);
                            assert_eq!(entry.key(), key);
                            assert_eq!(entry.expires(), ttl);
                            assert_eq!(entry.disk(), Some(at));
                            assert!(!entry.blessed());
                            assert_eq!(entry.inline_len(), None);
                            assert!(!entry.fits_in_place(len as usize));
                            assert!(matches!(entry.value(), ValueRef::OnDisk(v) if v.at() == at));
                            // A new time to live leaves the rest as it was.
                            // SAFETY: nobody else has the entry.
                            unsafe { entry.set_blessed(true) };
                            entry.set_access(77);
                            for expires in [None, Some(5)] {
                                let new = entry.remade(expires);
                                assert_eq!(new.key(), key);
                                assert_eq!(new.expires(), expires);
                                assert_eq!(new.disk(), Some(at));
                                assert_eq!((new.access(), new.blessed()), (77, true));
                                // SAFETY: made here with one hold, used no more.
                                unsafe { new.release() };
                            }
                            // SAFETY: as above.
                            unsafe { entry.release() };
                        }
                    }
                }
            }
        }
        for value in [&b""[..], &[1; 5000]] {
            let entry = Entry::string(b"key", value, None);
            assert_eq!(entry.disk(), None);
            // SAFETY: as above.
            unsafe { entry.release() };
        }
    }

    #[test]
    fn the_header_is_twelve_bytes_and_the_key_follows() {
        assert_eq!(HEADER, 12);
        let entry = Entry::string(b"key", b"value", None);
        assert_eq!(entry.size(), 12 + 3 + 5);
        assert_eq!(entry.key(), b"key");
        assert_eq!(entry.form(), INLINE);
        assert_eq!(entry.holders(), 1);
        assert!(!entry.has_ttl());
        assert_eq!(entry.expires(), None);
        // SAFETY: made here with one hold, used no more.
        unsafe { entry.release() };
        let long = vec![b'x'; 255];
        let entry = Entry::new(&long, KiviDBValue::List(Default::default()), None);
        assert_eq!(entry.key(), &long[..]);
        assert_eq!(entry.form(), WHOLE);
        assert_eq!(entry.size() % 8, 0);
        // SAFETY: as above.
        unsafe { entry.release() };
    }

    #[test]
    fn a_time_to_live_takes_twelve_bytes_before_the_key() {
        let at = 1_700_000_000_123u64;
        let entry = Entry::string(b"key", b"value", Some(at));
        assert_eq!(entry.size(), 12 + 12 + 3 + 5);
        assert!(entry.has_ttl());
        assert_eq!(entry.expires(), Some(at));
        assert_eq!(entry.key(), b"key");
        assert!(matches!(entry.value(), ValueRef::String(b) if b.as_bytes() == b"value"));
        entry.set_pos(77);
        assert_eq!(entry.pos(), 77);
        // SAFETY: the only hold, and nothing else has the entry.
        unsafe { entry.set_expires(at + 5) };
        assert_eq!(entry.expires(), Some(at + 5));
        // Remade without it, and with it again: key and value the same.
        let bare = entry.remade(None);
        assert_eq!(bare.size(), 12 + 3 + 5);
        assert_eq!(bare.expires(), None);
        let back = bare.remade(Some(at));
        assert_eq!(back.expires(), Some(at));
        assert!(matches!(back.value(), ValueRef::String(b) if b.as_bytes() == b"value"));
        // SAFETY: each made here with one hold, used no more.
        unsafe {
            entry.release();
            bare.release();
            back.release();
        }
        // A long key's length comes after the time.
        for klen in [254usize, 255, 1000] {
            let long = vec![b'y'; klen];
            let entry = Entry::new(&long, KiviDBValue::List(Default::default()), Some(at));
            assert_eq!(entry.key(), &long[..]);
            assert_eq!(entry.expires(), Some(at));
            assert_eq!(entry.size() % 8, 0);
            assert!(matches!(entry.value(), ValueRef::List(_)));
            let remade = entry.remade(None);
            assert_eq!(remade.key(), &long[..]);
            assert!(matches!(remade.value(), ValueRef::List(_)));
            // SAFETY: as above.
            unsafe {
                entry.release();
                remade.release();
            }
        }
    }

    /// An entry the table lets go of while another holds it is marked, with
    /// whether its string's bytes were counted too, and its count of holds
    /// is what it was; one let go of with no other hold is freed as before.
    /// (What is counted is the process's: see tests/eviction.rs.)
    #[test]
    fn an_entry_let_go_of_while_held_is_marked_for_its_last_hold() {
        const _: () = assert!(MAX_HOLDERS < LEFT_HELD_BYTES && HOLDERS < LEFT_HELD_BYTES);
        let big = vec![9u8; 2 * INLINE_MAX];
        for (bytes, kept, flags) in [
            (&b"inline"[..], false, LEFT_HELD),
            (&big[..], false, LEFT_HELD | LEFT_HELD_BYTES),
            // Taken to keep under another key: the bytes live on there.
            (&big[..], true, LEFT_HELD),
        ] {
            let entry = Entry::string(b"k", bytes, None);
            // SAFETY: the entry lives, with the table's hold (this one).
            let held = unsafe { EntryRef::new(entry) };
            assert_eq!(entry.holders(), 2);
            let value = if kept {
                // SAFETY: the table's hold, used no more.
                Some(unsafe { entry.into_value(true) })
            } else {
                // SAFETY: as above.
                unsafe { entry.let_go() };
                None
            };
            let word = entry.header().word.load(Ordering::Relaxed);
            assert_eq!(word & (LEFT_HELD | LEFT_HELD_BYTES), flags);
            assert_eq!(entry.holders(), 1);
            assert!(matches!(held.value(), ValueRef::String(b) if b.as_bytes() == bytes));
            // What the last hold takes back: the block, and the bytes if
            // they were counted.
            let block = allocated_size(entry.size());
            let counted = entry.held_size(flags & LEFT_HELD_BYTES != 0);
            if flags & LEFT_HELD_BYTES != 0 {
                assert!(counted > block + big.len());
            } else {
                assert_eq!(counted, block);
            }
            drop(held);
            drop(value);
        }
        let alone = Entry::string(b"k", &big, None);
        // SAFETY: the only hold, used no more.
        unsafe { alone.let_go() };
    }

    #[test]
    fn a_string_at_the_inline_edge_goes_out_of_line_for_its_time_to_live() {
        // Fits inline without a time to live, not with one.
        let key = b"k";
        let vlen = INLINE_MAX - HEADER - key.len();
        let bytes = vec![3u8; vlen];
        let entry = Entry::string(key, &bytes, None);
        assert_eq!(entry.form(), INLINE);
        let timed = entry.remade(Some(1));
        assert_eq!(timed.form(), WHOLE);
        assert!(matches!(timed.value(), ValueRef::String(b) if b.as_bytes() == &bytes[..]));
        let again = timed.remade(None);
        assert_eq!(again.form(), INLINE);
        // SAFETY: each made here with one hold, used no more.
        unsafe {
            entry.release();
            timed.release();
            again.release();
        }
    }
}
