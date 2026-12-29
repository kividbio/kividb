//! A `GET` of a large string, written to the socket from the value itself.
//!
//! A reply is a buffer of the command's own ([`resp_bulk`]), copied into the
//! connection's and from there by the kernel. For a value of tens of
//! megabytes the two buffers are most of the cost: each is mapped, faulted in
//! page by page and unmapped again for every reply, and the first is filled
//! under the shard's lock. So a `GET` of [`MIN`] bytes or more gives back only
//! the line that begins its reply, and leaves a hold on the value
//! ([`of`]); its connection writes the line, the value's bytes from where
//! they are and the line end ([`send`] on io_uring, [`write`] on Tokio)
//! before it runs the next command.
//!
//! **The bytes are those of the moment the command ran.** A [`SharedBytes`]
//! is changed in place only by its one holder: while the reply holds it, a
//! `SET`, `APPEND`, `SETRANGE` or `SETBIT` of the key makes a new block, and
//! a `DEL`, expiry or eviction lets go of the key's hold alone.
//!
//! **Its memory** is held until the reply is written or the connection ends.
//! It is shown in `CLIENT LIST`'s `omem`. As a connection writes one such
//! reply before it runs its next command, it holds one value at most, however
//! many `GET`s it sent. Where `client-output-buffer-limit` holds the client to
//! a limit (none does a normal client by default), what counts is all the
//! replies to what one read brought: there the value is copied into the reply
//! ([`build`]), which waits with the others and is counted with them.
//!
//! **Other connections** of the thread are served between two writes of at
//! most [`chunk`] bytes.
//!
//! Only a command of a connection that can wait leaves its value
//! (`BlockingCtl::awaitable`). In a script, in `MULTI`, and for the other
//! commands that reply with values, the reply is a buffer.
//!
//! [`resp_bulk`]: crate::resp::write::resp_bulk

use crate::commands::ctx::Ctx;
use crate::types::SharedBytes;

/// The shortest value written from where it is.
pub const MIN: usize = 64 * 1024;

/// The most one write of a large value takes, and one read of one
/// (`big_argument`): what the thread's other connections wait for, a
/// millisecond for 4 MiB on loopback. With one worker, which every
/// connection shares, 4 MiB: each turn more costs some of its throughput
/// (7 % of 32 MB `SET`s at 1 MiB). With several, 1 MiB: the rate is within a
/// few percent, and small `GET`s beside large ones wait half as long or less.
pub(crate) fn chunk() -> usize {
    if crate::vector::beside::workers() == 1 {
        4 * 1024 * 1024
    } else {
        1024 * 1024
    }
}

const LINE_END: &[u8] = b"\r\n";

/// The reply of a `GET` of `value`, a string with a block of its own (a
/// shorter one is in its key's entry, and copied from there).
#[inline(never)]
pub fn of(ctx: &mut Ctx, value: &SharedBytes) -> Vec<u8> {
    if value.len() < MIN {
        return crate::resp::write::resp_bulk(value);
    }
    leave(ctx, value.clone())
}

/// The line that begins the reply of a `GET` of `value`, the value left for
/// the connection to write; or, if it cannot, the whole reply.
#[cold]
#[inline(never)]
fn leave(ctx: &mut Ctx, value: SharedBytes) -> Vec<u8> {
    let Some(ctl) = ctx.blocking.as_mut().filter(|ctl| ctl.awaitable) else {
        return crate::resp::write::resp_bulk(&value);
    };
    let mut line = Vec::with_capacity(24);
    crate::resp::write::push_header(&mut line, b'$', value.len());
    ctl.value = Some(value);
    ctl.after = true;
    line
}

/// Make `reply`, the line [`of`] gave, the whole reply.
pub fn build(reply: &mut Vec<u8>, value: &[u8]) {
    reply.reserve_exact(value.len() + LINE_END.len());
    reply.extend_from_slice(value);
    reply.extend_from_slice(LINE_END);
}

/// How long the reply is that `before` and `value` make.
pub fn len(before: &[u8], value: &[u8]) -> usize {
    before.len() + value.len() + LINE_END.len()
}

/// What is left of a reply once `at` bytes of it are written, up to `chunk`.
fn rest<'a>(before: &'a [u8], value: &'a [u8], at: usize) -> [&'a [u8]; 3] {
    let mut skip = at;
    let mut room = chunk();
    [before, value, LINE_END].map(|part| {
        let from = skip.min(part.len());
        skip -= from;
        let to = part.len().min(from + room);
        room -= to - from;
        &part[from..to]
    })
}

/// Write `before`, `value` and a line end, other tasks of the thread having
/// their turn after each `chunk` bytes. A TLS stream is flushed, or the end of
/// the reply could stay in it.
pub async fn write<W>(to: &mut W, before: &[u8], value: &[u8]) -> std::io::Result<()>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::AsyncWriteExt as _;
    let len = len(before, value);
    let (mut at, mut turn) = (0, 0);
    while at < len {
        let parts = rest(before, value, at).map(std::io::IoSlice::new);
        // An empty slice in front is not taken by every writer for what it
        // is: from the first that is not.
        let from = parts.iter().take_while(|part| part.is_empty()).count();
        let n = to.write_vectored(&parts[from..]).await?;
        if n == 0 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        at += n;
        turn += n;
        if turn >= chunk() && at < len {
            turn = 0;
            tokio::task::yield_now().await;
        }
    }
    to.flush().await
}

#[cfg(target_os = "linux")]
pub use uring::send;

#[cfg(target_os = "linux")]
mod uring {
    use super::*;
    use std::os::fd::AsRawFd as _;
    use std::rc::Rc;
    use tokio_uring::net::TcpStream;

    /// A reply being written: what the kernel reads until each send is done.
    /// Boxed, so that it stays where the kernel was told it is; and the
    /// stream is in it, so that its descriptor stays open.
    struct Sending {
        stream: Rc<TcpStream>,
        before: Vec<u8>,
        value: SharedBytes,
        parts: [libc::iovec; 3],
        message: libc::msghdr,
    }

    struct Sent;

    impl tokio_uring::OneshotOutputTransform for Sent {
        type Output = (std::io::Result<usize>, Box<Sending>);
        type StoredData = Box<Sending>;

        fn transform_oneshot_output(
            self,
            sending: Box<Sending>,
            cqe: io_uring::cqueue::Entry,
        ) -> Self::Output {
            let sent = match cqe.result() {
                n if n >= 0 => Ok(n as usize),
                e => Err(std::io::Error::from_raw_os_error(-e)),
            };
            (sent, sending)
        }
    }

    /// Write `before`, `value` and a line end, a `sendmsg` of at most `chunk`
    /// bytes at a time: the thread's other connections are served between
    /// two, and while the socket has no room. Gives `before` back.
    ///
    /// Dropped before it is done (its connection ended), what it writes is
    /// kept until the kernel has let go of it.
    pub async fn send(
        stream: &Rc<TcpStream>,
        before: Vec<u8>,
        value: SharedBytes,
    ) -> (std::io::Result<()>, Vec<u8>) {
        let len = len(&before, &value);
        let nothing = libc::iovec {
            iov_base: std::ptr::null_mut(),
            iov_len: 0,
        };
        let mut sending = Box::new(Sending {
            stream: Rc::clone(stream),
            before,
            value,
            parts: [nothing; 3],
            // SAFETY: all zeros is a `msghdr` with no name, parts or control.
            message: unsafe { std::mem::zeroed() },
        });
        let mut at = 0;
        while at < len {
            sending.parts = rest(&sending.before, &sending.value, at).map(|part| libc::iovec {
                // Read only: it is sent.
                iov_base: part.as_ptr() as *mut libc::c_void,
                iov_len: part.len(),
            });
            sending.message.msg_iov = sending.parts.as_mut_ptr();
            sending.message.msg_iovlen = sending.parts.len() as _;
            let sqe = io_uring::opcode::SendMsg::new(
                io_uring::types::Fd(sending.stream.as_raw_fd()),
                &sending.message,
            )
            .flags(libc::MSG_NOSIGNAL as u32)
            .build();
            let (sent, back) = tokio_uring::UnsubmittedOneshot::new(sending, Sent, sqe)
                .submit()
                .await;
            sending = back;
            match sent {
                Ok(0) => {
                    return (Err(std::io::ErrorKind::WriteZero.into()), sending.before);
                }
                Ok(n) => at += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return (Err(e), sending.before),
            }
        }
        (Ok(()), sending.before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_a_reply_follow_each_other_whole() {
        let before = b"+OK\r\n$9000000\r\n".to_vec();
        let value: Vec<u8> = (0..9_000_000u32).map(|i| (i % 251) as u8).collect();
        let mut whole = before.clone();
        whole.extend_from_slice(&value);
        whole.extend_from_slice(b"\r\n");
        // Taken as written in full, and a few bytes at a time around each
        // seam.
        for step in [chunk(), chunk() - 1, 999_983] {
            let mut out = Vec::new();
            while out.len() < whole.len() {
                let parts = rest(&before, &value, out.len());
                let given: usize = parts.iter().map(|part| part.len()).sum();
                assert!(given > 0 && given <= chunk());
                let end = out.len() + given.min(step);
                for part in parts {
                    out.extend_from_slice(part);
                }
                out.truncate(end);
            }
            assert!(out == whole, "step {step}");
        }
        for at in (0..before.len() + 2).chain(whole.len() - 4..whole.len()) {
            let parts = rest(&before, &value, at).concat();
            assert!(whole[at..].starts_with(&parts));
        }
        assert!(rest(&before, &value, whole.len()).concat().is_empty());
    }
}
