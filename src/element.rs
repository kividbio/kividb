//! An element as a collection hands it out: bytes that lie in one of its
//! blocks, borrowed ([`Value`], [`Popped::Bytes`]), or an element kept in a
//! block of its own, given over whole when it is taken out
//! ([`Popped::Block`]). Either is its bytes (`Deref`).
//!
//! Collections that keep some elements apart and others packed together
//! (a list's chunks, a hash's block) hand out a [`Value`] so that their
//! callers need not know which: whoever wants the element beyond the
//! collection's lock takes it with [`Value::to_shared`], a copy.

use std::alloc::Layout;
use std::ops::Deref;
use std::ptr::NonNull;
use std::sync::Arc;

use crate::value_slab;

/// An element's bytes, borrowed from its collection.
#[derive(Clone, Copy)]
pub enum Value<'a> {
    Bytes(&'a [u8]),
}

impl<'a> Value<'a> {
    /// The element as shared bytes: a new copy.
    #[inline]
    pub fn to_shared(self) -> Arc<[u8]> {
        Arc::from(self.bytes())
    }

    /// The bytes, for as long as the collection is borrowed.
    #[inline]
    pub fn bytes(self) -> &'a [u8] {
        match self {
            Value::Bytes(bytes) => bytes,
        }
    }
}

impl Deref for Value<'_> {
    type Target = [u8];
    #[inline]
    fn deref(&self) -> &[u8] {
        self.bytes()
    }
}

impl AsRef<[u8]> for Value<'_> {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl PartialEq<[u8]> for Value<'_> {
    #[inline]
    fn eq(&self, other: &[u8]) -> bool {
        **self == *other
    }
}

impl std::fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", String::from_utf8_lossy(self))
    }
}

/// An element taken out of its collection: the block of its own it was
/// kept in, given over whole, or its bytes in a shared block, to be read
/// (copied) before that block is changed.
pub enum Popped<'a> {
    Block(Block),
    Bytes(&'a [u8]),
}

impl Popped<'_> {
    /// The element as shared bytes: a new copy.
    #[inline]
    pub fn into_shared(self) -> Arc<[u8]> {
        Arc::from(&*self)
    }
}

impl Deref for Popped<'_> {
    type Target = [u8];
    #[inline]
    fn deref(&self) -> &[u8] {
        match self {
            Popped::Block(block) => block,
            Popped::Bytes(bytes) => bytes,
        }
    }
}

/// An element in a block of its own, with one owner: how a list keeps each
/// element once it keeps them apart (`list_values`). The block holds the
/// bytes and nothing else, its length beside the pointer to it: a block of
/// 2,048 bytes for an element of 2,048.
///
/// The block is one of the slabs' (`value_slab::chunk_class_of`, the
/// classes of list chunks, which compaction never empties) while it takes
/// at most [`value_slab::CHUNK_MAX_BLOCK`] bytes, and the system
/// allocator's above that. Slabs take memory from the system a region at a
/// time and give a slab's pages back when it empties. The system allocator
/// (glibc) grows the heap of each thread's arena one page at a time, with
/// a call into the kernel (`mprotect`) for each page, which holds the
/// process's lock on its address space: with elements of a few kilobytes
/// pushed from many threads at once, the server spent its time in those
/// calls and waiting for that lock.
pub struct Block {
    to: NonNull<u8>,
    len: u32,
}

// SAFETY: a `Block` is the only owner of its block, as a `Box<[u8]>` is of
// its own; slab blocks and the system allocator's are given back on any
// thread (`value_slab::free` puts another thread's block on its slab's
// remote list).
unsafe impl Send for Block {}
// SAFETY: `&Block` gives only `&[u8]`.
unsafe impl Sync for Block {}

impl Block {
    /// The layout of a block of `len` bytes from the system allocator.
    #[inline]
    fn system_layout(len: usize) -> Layout {
        // Cannot fail: an element is at most 512 MB, aligned to 1.
        Layout::from_size_align(len, 1).expect("layout of an element")
    }

    /// A block holding a copy of `bytes`. An empty element takes none. An
    /// element is at most 512 MB: a command's argument, or an element a
    /// load checked (`list_values::MAX_ELEMENT`).
    #[inline]
    pub fn new(bytes: &[u8]) -> Block {
        let len = u32::try_from(bytes.len()).expect("an element is at most 512 MB");
        if bytes.is_empty() {
            return Block {
                to: NonNull::dangling(),
                len,
            };
        }
        let to = match value_slab::chunk_class_of(bytes.len()) {
            Some(class) => value_slab::alloc(class),
            None => {
                let layout = Self::system_layout(bytes.len());
                // SAFETY: the size is not zero.
                let p = unsafe { std::alloc::alloc(layout) };
                NonNull::new(p).unwrap_or_else(|| std::alloc::handle_alloc_error(layout))
            }
        };
        // SAFETY: the block is at least `len` bytes, nobody else's, and
        // apart from `bytes`.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.as_ptr(), bytes.len()) };
        Block { to, len }
    }

    /// The element's length.
    #[inline]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    /// Whether the element is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The element's bytes.
    #[inline]
    pub fn as_slice(&self) -> &[u8] {
        // SAFETY: the block's first `len` bytes, all written (none, and a
        // dangling pointer, for an empty element).
        unsafe { std::slice::from_raw_parts(self.to.as_ptr(), self.len()) }
    }

    /// The bytes the block takes: its class's size, or what was asked of
    /// the system allocator.
    #[inline]
    pub fn block_bytes(&self) -> usize {
        match self.len() {
            0 => 0,
            len => value_slab::chunk_class_of(len).map_or(len, value_slab::block_size),
        }
    }
}

impl Drop for Block {
    #[inline]
    fn drop(&mut self) {
        let len = self.len();
        if len == 0 {
            return;
        }
        match value_slab::chunk_class_of(len) {
            // SAFETY: a block of this size came from this class, and is
            // not used again.
            Some(class) => unsafe { value_slab::free(self.to, class) },
            // SAFETY: the system's, of `len` bytes, aligned to 1.
            None => unsafe { std::alloc::dealloc(self.to.as_ptr(), Self::system_layout(len)) },
        }
    }
}

impl Clone for Block {
    #[inline]
    fn clone(&self) -> Self {
        Block::new(self.as_slice())
    }
}

impl Deref for Block {
    type Target = [u8];
    #[inline]
    fn deref(&self) -> &[u8] {
        self.as_slice()
    }
}

impl AsRef<[u8]> for Block {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self.as_slice()
    }
}

impl From<&[u8]> for Block {
    #[inline]
    fn from(bytes: &[u8]) -> Self {
        Block::new(bytes)
    }
}

impl std::fmt::Debug for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", String::from_utf8_lossy(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_holds_its_bytes_in_every_size_class() {
        // Empty, slab classes of every kind, the largest a slab holds, and
        // the system allocator's above it.
        let largest_in_a_slab = value_slab::CHUNK_MAX_BLOCK;
        for len in [
            0,
            1,
            60,
            1_025,
            2_048,
            4_096,
            4_097,
            largest_in_a_slab,
            largest_in_a_slab + 1,
            100_000,
        ] {
            let bytes: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let block = Block::new(&bytes);
            assert_eq!(block.len(), len);
            assert_eq!(block.is_empty(), len == 0);
            assert_eq!(block.as_slice(), &bytes[..], "{len}");
            assert!(block.block_bytes() >= len, "{len}");
            let copy = block.clone();
            drop(block);
            assert_eq!(&*copy, &bytes[..], "{len}");
        }
    }

    #[test]
    fn an_element_of_a_few_kilobytes_is_in_a_slab() {
        // The elements of the lists that keep theirs apart: a 2 KB element
        // is a slab block, not the system allocator's, and takes 2 KB.
        for len in [1_025, 2_048, 4_096, value_slab::CHUNK_MAX_BLOCK] {
            assert!(value_slab::chunk_class_of(len).is_some(), "{len}");
        }
        assert_eq!(Block::new(&[7; 2_048]).block_bytes(), 2_048);
        assert_eq!(Block::new(&[7; 4_096]).block_bytes(), 4_096);
        assert_eq!(Block::new(b"").block_bytes(), 0);
        assert!(value_slab::chunk_class_of(value_slab::CHUNK_MAX_BLOCK + 1).is_none());
    }

    #[test]
    fn a_block_freed_on_another_thread_goes_back() {
        // Allocated on a thread that then ends (letting go of its slabs),
        // freed on another: every block's bytes are counted out where it
        // is freed.
        let blocks: Vec<Block> = std::thread::spawn(|| {
            (0..1_000)
                .map(|i| Block::new(&vec![i as u8; 2_048]))
                .collect()
        })
        .join()
        .unwrap();
        std::thread::spawn(move || {
            let mut blocks = blocks;
            for (i, block) in blocks.iter().enumerate() {
                assert_eq!(block.as_slice(), &vec![i as u8; 2_048][..]);
            }
            // No counter of its own (many threads): nothing to measure.
            let Some(before) = crate::memory_use::allocated_by_this_thread() else {
                return;
            };
            while let Some(block) = blocks.pop() {
                drop(block);
            }
            let after = crate::memory_use::allocated_by_this_thread().unwrap();
            assert_eq!(before - after, 1_000 * 2_048);
        })
        .join()
        .unwrap();
    }
}
