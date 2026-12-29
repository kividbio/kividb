//! The value of a large `SET`, read from the socket into the block the key
//! keeps.
//!
//! A request is read into the connection's buffer and run from there, and a
//! `SET` copies its value into a block of its own ([`SharedBytes`]). For a
//! value of tens of megabytes the buffer is as large as the block; the two
//! are mapped, faulted in page by page and, the buffer at once, unmapped
//! again for every request. So when a turn of a connection ends inside a
//! `SET`'s value of [`MIN`] bytes or more ([`MIN_ON_RING`] on io_uring), the
//! value is cut out of the request ([`cut`]): what has arrived of it moves to
//! a block for it, the rest is read there ([`receive`] on io_uring, [`read`] on Tokio), and the
//! request in the buffer goes on as one with an empty value. When it has all
//! arrived it is run with the block's bytes for its value, and `SET` keeps the
//! block itself ([`set`]) rather than a copy.
//!
//! **What a client can make the server hold** is what it has sent. A length
//! alone reserves [`FIRST`] bytes at most, no page of which is taken before its
//! bytes come, and the rest once those have come; what has not come is not
//! counted against `maxmemory`. `client-query-buffer-limit` holds the client
//! as it does for any argument, before the value is cut out
//! (`server::request_past_limit`) and after each read of it; what is read
//! shows in `CLIENT LIST`'s `qbuf`.
//!
//! **Other connections** of the thread are served between two reads of at
//! most [`chunk`] bytes.
//!
//! In `MULTI` the value is copied into the queue, as every argument is.

use crate::big_reply::chunk;
use crate::commands::blocking::BlockingCtl;
use crate::shared_bytes::Filling;
use crate::store::{ShardMap, Written};
use crate::types::{KiviDBValue, SharedBytes};

/// The shortest value cut out of its request on Tokio: at 64 KB there is
/// nothing in it.
pub const MIN: usize = 128 * 1024;
/// On io_uring. A shorter one is as fast from the connection's buffer there,
/// and faster where the workers have time to spare.
pub const MIN_ON_RING: usize = 1024 * 1024;

/// The longest there can be (Redis's `proto-max-bulk-len`).
const MAX: usize = 512 * 1024 * 1024;

/// The room a value's block begins with, if it is not shorter. A block of this
/// size is a mapping of its own in glibc: its pages are taken as they are
/// written, it grows by being remapped, not copied, and is given back whole.
/// Pieces of a megabyte would be cut from the thread's heap, whose top is
/// kept when they are freed.
const FIRST: usize = 32 * 1024 * 1024;

/// The most arguments of a `SET` whose value is cut out: `SET key value NX
/// GET EX seconds`.
const ARGUMENTS_MAX: usize = 7;

/// The number on the line at `at` of `request`, which begins with `kind`,
/// and where the next line begins.
fn number(request: &[u8], at: usize, kind: u8) -> Option<(usize, usize)> {
    let line = request.get(at..)?.strip_prefix(&[kind])?;
    let end = line.iter().take(12).position(|&b| b == b'\r')?;
    if line.get(end + 1) != Some(&b'\n') {
        return None;
    }
    let digits = std::str::from_utf8(&line[..end]).ok()?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, at + 1 + end + 2))
}

/// Where the line with the length of the value of `request`, a `SET`,
/// begins, where the value does, and its length, if that is [`MIN`] or more.
fn value_of_set(request: &[u8]) -> Option<(usize, usize, usize)> {
    let (count, at) = number(request, 0, b'*')?;
    let (name, at) = number(request, at, b'$')?;
    if !(3..=ARGUMENTS_MAX).contains(&count)
        || name != 3
        || !request.get(at..at + 3)?.eq_ignore_ascii_case(b"SET")
    {
        return None;
    }
    let (key, at) = number(request, at + 5, b'$')?;
    let line = at.checked_add(key)?.checked_add(2)?;
    let (len, value) = number(request, line, b'$')?;
    (MIN..=MAX).contains(&len).then_some((line, value, len))
}

/// Whether the value of `request`, which has not all arrived, is one to
/// [`cut`] out, of `min` bytes or more: no room is made for it in the
/// connection's buffer.
#[cold]
pub fn is_cut(request: &[u8], min: usize) -> bool {
    value_of_set(request).is_some_and(|(_, _, len)| len >= min)
}

/// Cut the value out of the request `buf` ends with, which begins at `from`
/// and has not all arrived, if it is a `SET` that stops inside a value of
/// `min` bytes or more: the request is then one with an empty value, and
/// the block has what has arrived. And how much of the request came before
/// the value.
pub fn cut(buf: &mut Vec<u8>, from: usize, min: usize) -> Option<(Filling, usize)> {
    let (line, value, len) = value_of_set(&buf[from..]).filter(|(_, _, len)| *len >= min)?;
    let head = value;
    let (line, value) = (from + line, from + value);
    let arrived = &buf[value..];
    if arrived.len() >= len {
        // Only its line end is still to come.
        return None;
    }
    let mut block = Filling::new(len, room_for(arrived.len(), len));
    block.push(arrived);
    buf.truncate(line);
    buf.extend_from_slice(b"$0\r\n");
    Some((block, head))
}

/// The room left to a value nothing has come of for
/// `query-buffer-idle-resize-after`, on Tokio.
const IDLE_ROOM: usize = 4 * 1024;

/// The room a value of `len` bytes has once `arrived` of them have.
fn room_for(arrived: usize, len: usize) -> usize {
    if arrived < FIRST { FIRST } else { len }
}

/// Make the block's next room, if it has none left.
fn make_room(block: &mut Filling) {
    if block.spare() == 0 {
        block.set_room(room_for(block.filled(), block.wanted()));
    }
}

/// What is told of each read of a value, as of any read.
pub struct Reads<'a> {
    pub activity: &'a crate::client_registry::Activity,
    pub query_buffer: &'a crate::client_registry::QueryBufferMetrics,
    /// What had arrived of the request before its value: with the value, what
    /// the client is shown to hold unread, and the value's room as free.
    pub besides: usize,
    /// What `client-query-buffer-limit` counts of the client: the argument,
    /// its line end included, and what its transaction has queued; 0 for one
    /// that is not held to it. Asked after each read: the setting can change.
    pub counted: usize,
    pub client_id: u64,
}

impl Reads<'_> {
    fn show(&self, block: &Filling) {
        self.query_buffer
            .update(self.besides + block.filled(), block.spare(), true);
    }

    /// Whether the client is still within `client-query-buffer-limit`.
    fn note(&self, n: usize, block: &Filling) -> bool {
        crate::stats::TOTAL_NET_INPUT_BYTES
            .fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
        crate::stats::record_read();
        self.activity.touch();
        self.activity.note_read(n);
        self.show(block);
        !crate::server::argument_past_limit(self.counted, self.client_id)
    }
}

/// Read the rest of a value into its block; `None` if the client went first,
/// or is past `client-query-buffer-limit`. When nothing comes for `idle`, the
/// room for what has not come is given up, and made again when more does.
pub async fn read<R>(
    from: &mut R,
    mut block: Filling,
    reads: Reads<'_>,
    idle: std::time::Duration,
) -> Option<SharedBytes>
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut empty = crate::memory_use::NotCounted::default();
    reads.show(&block);
    let mut turn = 0;
    while block.filled() < block.wanted() {
        make_room(&mut block);
        empty.set(block.spare());
        let room = block.spare().min(chunk());
        // SAFETY: the block's own room, not looked at before it is written.
        let into = unsafe {
            std::slice::from_raw_parts_mut(block.next().cast::<std::mem::MaybeUninit<u8>>(), room)
        };
        let mut into = tokio::io::ReadBuf::uninit(into);
        let read =
            std::future::poll_fn(|cx| std::pin::Pin::new(&mut *from).poll_read(cx, &mut into));
        if block.spare() <= IDLE_ROOM {
            read.await.ok()?;
        } else if let Ok(read) = tokio::time::timeout(idle, read).await {
            read.ok()?;
        } else {
            block.set_room(block.filled() + IDLE_ROOM);
            reads.show(&block);
            continue;
        }
        let n = into.filled().len();
        if n == 0 {
            return None;
        }
        // SAFETY: the read filled them.
        unsafe { block.wrote(n) };
        if !reads.note(n, &block) {
            return None;
        }
        turn += n;
        if turn >= chunk() {
            turn = 0;
            tokio::task::yield_now().await;
        }
    }
    Some(block.finish())
}

#[cfg(target_os = "linux")]
pub use uring::receive;

#[cfg(target_os = "linux")]
mod uring {
    use super::*;

    /// The room of a block for one read.
    struct Room {
        block: Filling,
        len: usize,
    }

    // SAFETY: the room is in the block, on the heap, and stays where it is
    // for as long as the block is not asked to grow, which only its owner can.
    unsafe impl tokio_uring::buf::IoBuf for Room {
        fn stable_ptr(&self) -> *const u8 {
            self.block.next()
        }
        fn bytes_init(&self) -> usize {
            0
        }
        fn bytes_total(&self) -> usize {
            self.len
        }
    }

    // SAFETY: as above, and nothing else can reach the block.
    unsafe impl tokio_uring::buf::IoBufMut for Room {
        fn stable_mut_ptr(&mut self) -> *mut u8 {
            self.block.next()
        }
        unsafe fn set_init(&mut self, _: usize) {}
    }

    /// [`read`], from a worker's ring.
    pub async fn receive(
        stream: &tokio_uring::net::TcpStream,
        mut block: Filling,
        reads: Reads<'_>,
    ) -> Option<SharedBytes> {
        let mut empty = crate::memory_use::NotCounted::default();
        reads.show(&block);
        while block.filled() < block.wanted() {
            make_room(&mut block);
            empty.set(block.spare());
            let len = block.spare().min(chunk());
            let (read, room) = stream.read(Room { block, len }).await;
            block = room.block;
            match read {
                Ok(n) if n > 0 => {
                    // SAFETY: the kernel wrote them, and no more than `len`.
                    unsafe { block.wrote(n) };
                    if !reads.note(n, &block) {
                        return None;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                _ => return None,
            }
        }
        Some(block.finish())
    }
}

/// `SET` of `value` to `key`: of the block it is in, if the connection has one
/// for it, instead of a copy. The connection holds the block too until the
/// command is over, so nothing writes in it while the command's record is
/// made for the AOF and the replicas. `expiry` is the key's time to live from
/// now on, if it does not keep the one it has.
#[cold]
#[inline(never)]
pub fn set(
    ctl: Option<&mut &mut BlockingCtl>,
    map: &mut ShardMap,
    key: &[u8],
    value: &[u8],
    expiry: Option<Option<u64>>,
) -> Written {
    let given = ctl.and_then(|ctl| {
        ctl.argument
            .take_if(|block| std::ptr::eq(block.as_slice(), value))
    });
    let Some(block) = given else {
        return match expiry {
            None => map.set_str(key, value),
            Some(expiry) => map.set_str_expiring(key, value, expiry),
        };
    };
    let block = KiviDBValue::String(block);
    match expiry {
        None => map.insert(key, block),
        Some(expiry) => map.insert_expiring(key, block, expiry),
    }
    .map_or(Written::New, Written::Replaced)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(value: &[u8], tail: &[u8]) -> Vec<u8> {
        let count = if tail.is_empty() { 3 } else { 4 };
        let head = format!("*{count}\r\n$3\r\nsEt\r\n$2\r\nk\r\r\n${}\r\n", value.len());
        [head.as_bytes(), value, b"\r\n", tail].concat()
    }

    /// The head of [`request`], as long as the value is of six digits.
    const HEAD: usize = 30;

    #[test]
    fn a_value_is_cut_out_wherever_its_bytes_stop() {
        let value: Vec<u8> = (0..140_000u32).map(|i| (i % 253) as u8).collect();
        let whole = request(&value, b"$2\r\nNX\r\n");
        for at in [0, 1, 40_000, value.len() - 1] {
            let mut buf = b"PING\r\n".to_vec();
            buf.extend_from_slice(&whole[..HEAD + at]);
            let (mut block, head) = cut(&mut buf, 6, MIN).expect("cut");
            assert_eq!(head, HEAD);
            assert_eq!(buf, b"PING\r\n*4\r\n$3\r\nsEt\r\n$2\r\nk\r\r\n$0\r\n");
            assert_eq!((block.wanted(), block.filled()), (value.len(), at));
            block.push(&value[at..]);
            assert_eq!(&*block.finish(), &value[..]);
            // It goes on as a request with an empty value.
            buf.extend_from_slice(&whole[HEAD + value.len()..]);
            let (len, cmd) = crate::resp::parse::parse_request(&buf[6..])
                .unwrap()
                .unwrap();
            assert_eq!(len, buf.len() - 6);
            assert_eq!(cmd, [&b"sEt"[..], b"k\r", b"", b"NX"]);
        }
    }

    #[test]
    fn what_is_not_a_large_value_of_a_set_stays() {
        let value = vec![b'v'; 140_000];
        let whole = request(&value, b"");
        // Cut inside the head, or with only the line end to come.
        for at in (0..HEAD).chain([HEAD + value.len(), whole.len() - 1]) {
            let mut buf = whole[..at].to_vec();
            assert!(cut(&mut buf, 0, MIN).is_none(), "{at}");
            assert_eq!(buf, whole[..at]);
        }
        for other in [
            &b"*3\r\n$3\r\nGET\r\n$1\r\nk\r\n$140000\r\nab"[..],
            b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$131071\r\nab",
            b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$536870913\r\nab",
            b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$-140000\r\nab",
            b"*3\r\n$3\r\nSET\r\n$140000\r\nab",
            b"*2\r\n$3\r\nSET\r\n$1\r\nk\r\n$140000\r\nab",
            b"*8\r\n$3\r\nSET\r\n$1\r\nk\r\n$140000\r\nab",
            b"*5\r\n$4\r\nMSET\r\n$1\r\nk\r\n$140000\r\nab",
            b"*3\r\n$3\r\nSET\r\n$99999999999999999999\r\nk",
            b"SET k $140000\r\n",
        ] {
            let mut buf = other.to_vec();
            assert!(cut(&mut buf, 0, MIN).is_none(), "{}", other.escape_ascii());
            assert!(!is_cut(other, MIN));
            assert_eq!(buf, other);
        }
    }

    #[test]
    fn a_long_value_gets_its_room_once_the_first_is_filled() {
        let len = 5 * FIRST / 2;
        let mut buf = format!("*3\r\n$3\r\nSET\r\n$1\r\nk\r\n${len}\r\n").into_bytes();
        let (mut block, _) = cut(&mut buf, 0, MIN).expect("cut");
        assert_eq!(block.spare(), FIRST);
        let piece: Vec<u8> = (0..FIRST / 2).map(|i| (i % 249) as u8).collect();
        block.push(&piece);
        make_room(&mut block);
        assert_eq!(block.spare(), FIRST / 2);
        // Its room given up while nothing comes, and made again.
        block.set_room(block.filled() + 1);
        assert_eq!(block.spare(), 1);
        block.push(&piece[..1]);
        make_room(&mut block);
        assert_eq!(block.spare(), FIRST / 2 - 1);
        block.push(&piece[1..]);
        make_room(&mut block);
        for _ in 2..5 {
            block.push(&piece);
            make_room(&mut block);
        }
        let value = block.finish();
        assert_eq!(value.len(), len);
        assert!(value.chunks(FIRST / 2).all(|chunk| chunk == piece));
        assert_eq!(value.spare(), 0);
        // Partly filled, and let go of.
        let mut block = Filling::new(len, FIRST);
        block.push(&piece[..100]);
        drop(block);
    }
}
