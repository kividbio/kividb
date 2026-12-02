//! Replies of picks made with replacement: `SRANDMEMBER`, `HRANDFIELD` and
//! `ZRANDMEMBER` with a negative count, where an element may come up more
//! than once and the count is not bounded by the size of the key.
//!
//! - Up to as many picks as the key has elements are made where the key is
//!   stored, under its shard's read lock: work bounded by the key's size, as
//!   `SMEMBERS` is.
//! - For more picks than that, each element's encoded reply is copied out
//!   under the lock (again bounded by the key's size), and the picks are
//!   made from the copy once the lock is let go: writers to the shard wait
//!   for the copy only.
//!
//! Either way the reply is built up to a ceiling, checked after each pick:
//! the `normal` class's hard `client-output-buffer-limit` when it is set,
//! else [`DEFAULT_CEILING`]. A reply that would go past it is answered with
//! an error instead, and nothing more of it is built.

use crate::commands::ctx::Ctx;
use crate::resp::write::{push_header, resp_error};
use rand::Rng;

/// The ceiling of a reply of repeated picks when the `normal` class has no
/// hard `client-output-buffer-limit`: 512 MB.
pub const DEFAULT_CEILING: usize = 512 << 20;

/// The most bytes a reply of repeated picks is built to, for this client.
pub fn ceiling(ctx: &Ctx) -> usize {
    let hard = ctx
        .pubsub
        .limits()
        .get(crate::output_limits::Class::Normal)
        .hard;
    if hard == 0 {
        DEFAULT_CEILING
    } else {
        usize::try_from(hard).unwrap_or(usize::MAX)
    }
}

/// The answer to picks whose reply would be larger than `ceiling`.
pub fn over(ceiling: usize) -> Vec<u8> {
    resp_error(&format!(
        "ERR the reply would be larger than {ceiling} bytes (client-output-buffer-limit)"
    ))
}

/// Whether `count` picks from `len` elements are made from a copy, after the
/// lock is let go: when there are more picks than elements.
#[inline]
pub fn from_copy(count: u64, len: usize) -> bool {
    count > len as u64
}

/// An array header for `entries` elements, with room for the first picks.
pub fn start(entries: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + entries.min(1 << 12) as usize * 16);
    push_header(&mut out, b'*', entries as usize);
    out
}

/// One bulk string, appended to `out`.
#[inline]
pub fn push_bulk(out: &mut Vec<u8>, bytes: &[u8]) {
    push_header(out, b'$', bytes.len());
    out.extend_from_slice(bytes);
    out.extend_from_slice(b"\r\n");
}

/// `count` picks, each appended to `out` by `pick`: the reply, or the error
/// of [`over`] once it would be larger than `ceiling`.
pub fn build(
    mut out: Vec<u8>,
    count: u64,
    ceiling: usize,
    mut pick: impl FnMut(&mut Vec<u8>),
) -> Vec<u8> {
    for _ in 0..count {
        pick(&mut out);
        if out.len() > ceiling {
            return over(ceiling);
        }
    }
    out
}

/// A key's elements as their replies, copied out under the lock: one buffer,
/// where each element ends in it, and the shortest element's length.
#[derive(Debug)]
pub struct Elements {
    bytes: Vec<u8>,
    ends: Vec<usize>,
    shortest: usize,
}

impl Elements {
    pub fn with_capacity(len: usize) -> Self {
        Elements {
            bytes: Vec::new(),
            ends: Vec::with_capacity(len),
            shortest: usize::MAX,
        }
    }

    /// One element, written by `encode` as it is to appear in the reply.
    #[inline]
    pub fn add(&mut self, encode: impl FnOnce(&mut Vec<u8>)) {
        let from = self.bytes.len();
        encode(&mut self.bytes);
        self.shortest = self.shortest.min(self.bytes.len() - from);
        self.ends.push(self.bytes.len());
    }

    /// `count` picks, each element as likely as another, appended to `out`
    /// (its header written): the reply, or the error of [`over`]. A count
    /// of the shortest element alone past the ceiling is answered at once,
    /// with nothing picked.
    pub fn picks(&self, out: Vec<u8>, count: u64, ceiling: usize) -> Vec<u8> {
        if self.ends.is_empty() {
            return out;
        }
        let least = (self.shortest as u128) * (count as u128) + out.len() as u128;
        if least > ceiling as u128 {
            return over(ceiling);
        }
        let mut rng = rand::thread_rng();
        build(out, count, ceiling, |out| {
            let at = rng.gen_range(0..self.ends.len());
            let from = if at == 0 { 0 } else { self.ends[at - 1] };
            out.extend_from_slice(&self.bytes[from..self.ends[at]]);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_are_whole_elements_and_stop_at_the_ceiling() {
        let mut copy = Elements::with_capacity(2);
        copy.add(|out| push_bulk(out, b"a"));
        copy.add(|out| push_bulk(out, b"bc"));
        let reply = copy.picks(start(1000), 1000, DEFAULT_CEILING);
        let mut rest = &reply[b"*1000\r\n".len()..];
        let (mut a, mut bc) = (0, 0);
        while !rest.is_empty() {
            if let Some(tail) = rest.strip_prefix(b"$1\r\na\r\n".as_slice()) {
                a += 1;
                rest = tail;
            } else if let Some(tail) = rest.strip_prefix(b"$2\r\nbc\r\n".as_slice()) {
                bc += 1;
                rest = tail;
            } else {
                panic!("not an element: {rest:?}");
            }
        }
        assert_eq!(a + bc, 1000);
        assert!(a > 350 && bc > 350, "{a} {bc}");

        assert_eq!(
            copy.picks(start(u64::MAX >> 1), u64::MAX >> 1, 4096),
            over(4096)
        );
        // Within the ceiling by the shortest element alone, past it by the
        // picks made: refused as the reply grows.
        let mut mixed = Elements::with_capacity(2);
        mixed.add(|out| push_bulk(out, b"a"));
        mixed.add(|out| push_bulk(out, &[b'x'; 1000]));
        assert_eq!(mixed.picks(start(500), 500, 4096), over(4096));
        assert_eq!(build(start(3), 3, 1 << 20, |out| push_bulk(out, b"x")), {
            let mut want = b"*3\r\n".to_vec();
            for _ in 0..3 {
                want.extend_from_slice(b"$1\r\nx\r\n");
            }
            want
        });
    }
}
