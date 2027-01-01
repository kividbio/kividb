use crate::commands;
use crate::pubsub::PubSubHub;
use crate::resp;
use crate::store;
use crate::vector;
use crate::watch::WatchNotifier;
use commands::ctx::{Ctx, RESP_VERSION, with_no_touch};
use parking_lot::RwLock;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, split};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio::sync::mpsc;

/// Hooks shared by plain TCP and TLS streams before `split`.
pub trait PrepareIoStream {
    fn prepare_io(&mut self) -> std::io::Result<()>;

    /// The socket underneath, where whether the client has gone can be asked
    /// of the kernel (see `socket_says_gone`). Linux only; `None` elsewhere.
    fn socket_fd(&self) -> Option<i32> {
        None
    }

    /// The address the client connected to: `laddr` in `CLIENT LIST`.
    fn local_address(&self) -> Option<std::net::SocketAddr> {
        None
    }
}

impl PrepareIoStream for TcpStream {
    fn prepare_io(&mut self) -> std::io::Result<()> {
        crate::listen::keep_alive(socket2::SockRef::from(&*self));
        self.set_nodelay(true)
    }

    fn local_address(&self) -> Option<std::net::SocketAddr> {
        self.local_addr().ok()
    }

    #[cfg(target_os = "linux")]
    fn socket_fd(&self) -> Option<i32> {
        Some(std::os::fd::AsRawFd::as_raw_fd(self))
    }
}

#[cfg(feature = "tls")]
impl PrepareIoStream for tokio_rustls::server::TlsStream<TcpStream> {
    fn prepare_io(&mut self) -> std::io::Result<()> {
        crate::listen::keep_alive(socket2::SockRef::from(self.get_ref().0));
        self.get_mut().0.set_nodelay(true)
    }

    fn local_address(&self) -> Option<std::net::SocketAddr> {
        self.get_ref().0.local_addr().ok()
    }

    #[cfg(target_os = "linux")]
    fn socket_fd(&self) -> Option<i32> {
        Some(std::os::fd::AsRawFd::as_raw_fd(self.get_ref().0))
    }
}

/// Whether the kernel says the client at the other end of `fd` has gone:
/// closed its connection or its sending side, or reset it. Asked of `poll`,
/// for `POLLRDHUP`, which reports the end whatever is unread before it, and
/// which does not wait for the runtime's reactor to have taken the event in
/// (see `server_uring::peer_has_gone`).
#[cfg(target_os = "linux")]
fn socket_says_gone(fd: Option<i32>) -> bool {
    let Some(fd) = fd else {
        return false;
    };
    let mut look = libc::pollfd {
        fd,
        events: libc::POLLRDHUP,
        revents: 0,
    };
    // SAFETY: one `pollfd` that outlives the call, on a descriptor the
    // connection holds open; a timeout of 0 returns at once.
    let ready = unsafe { libc::poll(&mut look, 1, 0) };
    ready > 0
        && look.revents & (libc::POLLRDHUP | libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0
}

#[cfg(not(target_os = "linux"))]
fn socket_says_gone(_fd: Option<i32>) -> bool {
    false
}

/// Whether what a waiting connection has read and not yet run has grown
/// past `client-query-buffer-limit` (1 GB unless set): the client is then
/// closed, as Redis closes one whose query buffer reaches the limit.
/// Otherwise a client that kept sending while it waited — in a blocking
/// command, a pause, `WAIT` — would be read into memory without end.
/// `base` is what it already holds unread elsewhere — its `buffer` past
/// what has run — and `from` the prefix of `carried` already moved on:
/// the limit binds the two together, not each alone (#869). The source of a
/// slot import under way here (`activity`) is held to
/// [`resp::parse::REQUEST_MAX`] alone, or the limit if it is higher.
pub(crate) fn carried_too_much(
    base: usize,
    carried: &[u8],
    from: usize,
    activity: &crate::client_registry::Activity,
) -> bool {
    let held = base + carried.len() - from;
    // Only past the least the limit can be set to is the setting looked up.
    if held <= resp::parse::QUERY_BUFFER_LIMIT_MIN {
        return false;
    }
    let limit = query_buffer_limit();
    if held <= limit || (held <= resp::parse::REQUEST_MAX && activity.import_source()) {
        return false;
    }
    log_warn!(
        "Closing a client that held {held} unread bytes, past client-query-buffer-limit ({limit})"
    );
    crate::stats::QUERY_BUFFER_LIMIT_DISCONNECTIONS.fetch_add(1, Ordering::Relaxed);
    true
}

/// `client-query-buffer-limit` as it is set now.
#[cold]
fn query_buffer_limit() -> usize {
    crate::commands::server::remembered_config("client-query-buffer-limit")
        .and_then(|limit| limit.parse::<usize>().ok())
        .unwrap_or(1 << 30)
}

/// A client is closed for a request that needs `held` bytes unread: said in
/// the log, and counted.
#[cold]
fn close_for_request(client_id: u64, held: usize, limit: usize) -> bool {
    log_warn!(
        "Closing client id={client_id}: its request needs {held} bytes held unread, past \
         client-query-buffer-limit ({limit})"
    );
    crate::stats::QUERY_BUFFER_LIMIT_DISCONNECTIONS.fetch_add(1, Ordering::Relaxed);
    true
}

/// Whether a client whose request is still arriving is past
/// `client-query-buffer-limit`, by the argument that is arriving
/// (`Progress::held`) and the arguments its open transaction has queued, and
/// is to be closed: with no error, as Redis closes one, after the replies it
/// is owed. `request` is what is unread from that request on.
///
/// Not the source of a slot import under way here, whose writes are its own
/// clients', as Redis exempts the link of one. What a master sends its
/// replica, and a replica its master, is not read by the connection loops.
///
/// `cut_out` is the length of the argument that was cut out of the request,
/// and has arrived (`big_argument`): it is of the whole.
#[inline(never)]
pub(crate) fn request_past_limit(
    progress: &resp::parse::Progress,
    request: &[u8],
    cut_out: usize,
    tx: &commands::transaction::TxState,
    cluster: &crate::cluster::ClusterState,
    client_id: u64,
) -> bool {
    let queued = tx.queued_bytes();
    // Only past the least the limit can be set to is the setting looked up.
    if request.len().max(progress.minimum_capacity()) + cut_out + queued
        <= resp::parse::QUERY_BUFFER_LIMIT_MIN
    {
        return false;
    }
    let Some((argument, whole)) = progress.held(request) else {
        return false;
    };
    let whole = whole + cut_out;
    let limit = query_buffer_limit();
    if whole > limit.max(resp::parse::REQUEST_MAX) {
        return close_for_request(client_id, whole, limit);
    }
    if argument + queued <= limit
        || crate::cluster::migration::is_import_data(cluster, request, client_id)
    {
        return false;
    }
    close_for_request(client_id, argument + queued, limit)
}

/// Whether an argument that is being read into a block of its own
/// (`big_argument`) is past `client-query-buffer-limit`, by the bytes
/// `counted`: the client is then closed.
pub(crate) fn argument_past_limit(counted: usize, client_id: u64) -> bool {
    if counted <= resp::parse::QUERY_BUFFER_LIMIT_MIN {
        return false;
    }
    let limit = query_buffer_limit();
    counted > limit && close_for_request(client_id, counted, limit)
}

/// Whether the arguments of the open transaction, `tx`, are past
/// `client-query-buffer-limit`, which counts them as it counts what is
/// unread: the client is then closed.
#[inline]
pub(crate) fn transaction_past_limit(tx: &commands::transaction::TxState, client_id: u64) -> bool {
    let queued = tx.queued_bytes();
    if queued <= resp::parse::QUERY_BUFFER_LIMIT_MIN {
        return false;
    }
    let limit = query_buffer_limit();
    queued > limit && close_for_request(client_id, queued, limit)
}

#[inline(always)]
fn ascii_eq_ignore_case(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// Same first-byte filter as server_uring — avoids String allocation
/// on the fast path for GET/SET/DEL/INCR and all other normal commands.
#[inline(always)]
fn needs_slow_path(cmd0: &[u8]) -> bool {
    let first = cmd0.first().copied().unwrap_or(0) | 0x20;
    if !matches!(
        first,
        b's' | b'p' | b'm' | b'd' | b'w' | b'u' | b'e' | b'a' | b'h' | b'r' | b'c'
    ) {
        return false;
    }
    // CLIENT first: none of the rest starts with `c`, so a `c` command
    // runs just this one compare, and every other command in the set runs
    // only the one extra.
    ascii_eq_ignore_case(cmd0, b"CLIENT")
        || ascii_eq_ignore_case(cmd0, b"SUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"PSUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"SSUBSCRIBE")
        // The UNSUBSCRIBE family only ever reached the RESP2 subscriber loop
        // before, so it never needed the slow path. RESP3 clients now handle
        // these inline in the main loop, which lives on the slow path. Each
        // check is a length comparison first, so hot commands sharing the same
        // first byte (SET, GET, ...) bail out immediately.
        || ascii_eq_ignore_case(cmd0, b"UNSUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"PUNSUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"SUNSUBSCRIBE")
        || ascii_eq_ignore_case(cmd0, b"PSYNC")
        || ascii_eq_ignore_case(cmd0, b"SYNC")
        || ascii_eq_ignore_case(cmd0, b"MULTI")
        || ascii_eq_ignore_case(cmd0, b"DISCARD")
        || ascii_eq_ignore_case(cmd0, b"WATCH")
        || ascii_eq_ignore_case(cmd0, b"UNWATCH")
        || ascii_eq_ignore_case(cmd0, b"EXEC")
        || ascii_eq_ignore_case(cmd0, b"AUTH")
        || ascii_eq_ignore_case(cmd0, b"RESET")
        || ascii_eq_ignore_case(cmd0, b"HELLO")
        || ascii_eq_ignore_case(cmd0, b"WAITAOF")
        || ascii_eq_ignore_case(cmd0, b"WAIT")
        || ascii_eq_ignore_case(cmd0, b"MONITOR")
        // Answered with nothing when it goes ahead: see `shutdown`.
        || ascii_eq_ignore_case(cmd0, b"SHUTDOWN")
}

/// Await a parked blocking command.
///
/// When a handler parks, the connection loop awaits the delivery and then
/// re-dispatches the *same* command — it simply does not advance `parse_offset`,
/// so the next turn of the parse loop re-reads the same bytes out of `buffer`.
/// That is what lets a single `Ctx` construction site serve both the initial
/// dispatch and the resume, with no extra allocation on the non-blocking path.
///
/// `Ok(())` means the delivery is stored and the caller should re-dispatch the
/// same command; `Err(reply)` means reply with this instead and move on.
#[allow(clippy::too_many_arguments)]
async fn park_blocking<S, R>(
    mut wait: crate::commands::blocking::BlockingWait,
    slot: &mut crate::commands::blocking::BlockingSlot,
    writer: &Arc<Mutex<tokio::io::WriteHalf<S>>>,
    combined: &mut Vec<u8>,
    subscriptions: Option<&crate::pubsub::Subscriptions>,
    waiter: &mut Waiter<'_, R>,
    limit: HardLimit,
) -> Result<(), Vec<u8>>
where
    S: AsyncWrite + Unpin + Send + 'static,
    R: tokio::io::AsyncRead + Unpin + Send,
{
    // No wait: a write that got past a `CLIENT PAUSE` before it was set
    // (`blocking::hold_for_pause`). Read again, and held by the pause check.
    if wait.held_by_pause() {
        slot.held_by_pause();
        return Ok(());
    }
    // A command that found a script on its hash tags (`blocking::hold_for_tags`).
    #[cfg(feature = "lua")]
    if let Some(busy) = wait.take_tags() {
        return wait_for_tags(busy, slot, writer, combined, subscriptions, waiter, limit).await;
    }
    // A command whose values are on disk (`blocking::hold_for_disk`).
    if let Some(reads) = wait.take_disk() {
        slot.held_by_pause();
        // A client that has gone must not take an element: for a blocking
        // command its end is its end, as while it stands in line.
        let a_moment = !slot.resuming() && !reads.takes;
        // One that waits for room was not shown to `MONITOR` yet.
        let shown = reads.room.is_none();
        let done = reads.done();
        match asleep_until(
            done,
            a_moment,
            writer,
            combined,
            subscriptions,
            waiter,
            limit,
        )
        .await
        {
            // As for a client that is woken in line: its end may be there too,
            // and not have been the arm picked.
            Some(Ok(_))
                if !a_moment
                    && gone_by_now(
                        &mut *waiter.reader,
                        ReadAhead {
                            carried: &mut *waiter.carried,
                            carried_from: waiter.carried_from,
                            held_elsewhere: waiter.held_elsewhere,
                        },
                        waiter.activity,
                        waiter.socket_fd,
                    ) => {}
            Some(Ok(pins)) => {
                slot.holds(pins);
                if shown {
                    slot.runs_again(waiter.activity.commands_run());
                }
                return Ok(());
            }
            Some(Err(e)) => {
                slot.fails(waiter.activity.commands_run(), e);
                return Ok(());
            }
            None => {}
        }
        waiter.interrupted.gone = true;
        if slot.resuming() {
            slot.make_gone();
            return Ok(());
        }
        slot.release_count();
        return Err(Vec::new());
    }
    if slot.in_resume() && !wait.may_repark() {
        // A resumed handler parked again — it forgot its resume check. Reply
        // as if the wait timed out rather than looping forever.
        slot.clear_resume();
        slot.release_count();
        return Err(crate::resp::write::resp_null_array());
    }

    // Flush replies to anything pipelined ahead of this command before we go to
    // sleep. Without this a client sending `SET a 1` and `BLPOP k 0` in one
    // packet would not see the `+OK` until the BLPOP finally returned.
    // Polled once here, as the connection's own write is: the client is read
    // meanwhile only if it does not finish at once.
    let flushed = {
        let mut flush = std::pin::pin!(write_tcp_batch(writer, combined));
        match std::future::poll_fn(|cx| std::task::Poll::Ready(flush.as_mut().poll(cx))).await {
            std::task::Poll::Ready(flushed) => flushed,
            std::task::Poll::Pending => {
                read_while_writing(
                    flush,
                    waiter.reader,
                    ReadAhead {
                        carried: waiter.carried,
                        carried_from: waiter.carried_from,
                        held_elsewhere: waiter.held_elsewhere,
                    },
                    waiter.kill_rx,
                    waiter.activity,
                    limit,
                )
                .await
            }
        }
    };
    if flushed.is_err() {
        // Socket is gone, or the client went past a limit or was killed while
        // it was written. Don't park: the client has gone, and what was left
        // to write to it goes with it.
        combined.clear();
        waiter.interrupted.gone = true;
        slot.release_count();
        return Err(Vec::new());
    }
    if let Some(subs) = subscriptions {
        subs.flushed();
    }

    let refused_on_replica = wait.refused_on_replica();
    let only_a_moment = wait.only_a_moment();
    let park_epoch = wait.role_epoch();
    let block_state = wait.take_state();
    #[cfg(debug_assertions)]
    if let Some(delay) = crate::commands::blocking::test_park_delay() {
        tokio::time::sleep(delay).await;
    }
    // Counted as blocked until the dispatch that resumes it has been counted
    // in `commandstats`: a resumed command that parks again goes on with
    // the count it has (#896).
    let mut counted = slot.take_count();
    let (unblock_tx, mut unblock_rx) = tokio::sync::oneshot::channel();
    if !only_a_moment {
        waiter
            .client_registry
            .set_blocked(waiter.client_id, Some(unblock_tx), wait.has_timeout());
    }
    let mut unblockable = !only_a_moment;
    let delivery = if !only_a_moment
        && crate::commands::blocking::ended_by_role_change(
            park_epoch,
            refused_on_replica,
            waiter.repl_state,
        ) {
        // This node became a replica before the client was listed as
        // blocked, so the sweep that ends blocked clients passed it by.
        waiter.interrupted.role_changed = true;
        None
    } else {
        if !only_a_moment {
            counted.get_or_insert_with(crate::commands::blocking::BlockedCount::enter);
        }
        let waiting = wait.wait();
        tokio::pin!(waiting);
        let mut temp = [0u8; 4096];
        let mut reading = true;
        loop {
            tokio::select! {
                delivery = &mut waiting => {
                    // Woken: what it waited for may be there, for it to take
                    // on the dispatch that resumes it. A client that has
                    // gone in the meantime must not take it — and its end,
                    // ready at the same moment, may not have been the arm
                    // picked — so the socket is looked at now.
                    if !only_a_moment && gone_by_now(
                        waiter.reader,
                        ReadAhead {
                            carried: waiter.carried,
                            carried_from: waiter.carried_from,
                            held_elsewhere: waiter.held_elsewhere,
                        },
                        waiter.activity,
                        waiter.socket_fd,
                    ) {
                        waiter.interrupted.gone = true;
                        break None;
                    }
                    #[cfg(debug_assertions)]
                    if delivery.is_some()
                        && let Some(delay) = crate::commands::blocking::test_woken_delay()
                    {
                        tokio::time::sleep(delay).await;
                    }
                    break delivery;
                }
                // The client's side of the connection, while it waits: more
                // commands, which wait their turn — or the end of it. A
                // client that has gone must not be left in line for an
                // element nobody will receive.
                read = waiter.reader.read(&mut temp), if reading => match read {
                    // It has shut its side, and may be reading still: it is
                    // sent the reply, as if the command had run here.
                    Ok(0) if only_a_moment => {
                        reading = false;
                        if let Some(state) = &block_state {
                            state.client_shut();
                        }
                    }
                    Ok(n) if n > 0 => {
                        crate::stats::TOTAL_NET_INPUT_BYTES.fetch_add(n as u64, Ordering::Relaxed);
                        crate::stats::record_read();
                        waiter.carried.extend_from_slice(&temp[..n]);
                        // The client sent something while it was parked, so it
                        // is not idle: restart its idle clock.
                        waiter.activity.touch();
                        if carried_too_much(
                            waiter.held_elsewhere,
                            waiter.carried,
                            waiter.carried_from,
                            waiter.activity,
                        ) {
                            // Not a command that blocks: the rest stays on the
                            // socket until it is done.
                            if only_a_moment {
                                reading = false;
                                continue;
                            }
                            waiter.interrupted.gone = true;
                            break None;
                        }
                    }
                    _ => {
                        waiter.interrupted.gone = true;
                        break None;
                    }
                },
                _ = &mut *waiter.kill_rx => {
                    waiter.interrupted.gone = true;
                    break None;
                }
                how = &mut unblock_rx, if unblockable => match how {
                    Ok(how) => {
                        waiter.interrupted.unblocked_with_error =
                            how == crate::commands::blocking::Unblock::Error;
                        waiter.interrupted.role_changed =
                            how == crate::commands::blocking::Unblock::RoleChange;
                        unblockable = false;
                        break None;
                    }
                    Err(_) => unblockable = false,
                },
            }
        }
    };
    waiter
        .client_registry
        .set_blocked(waiter.client_id, None, false);
    // A `CLIENT UNBLOCK` that took the client off the list just as its
    // wait ended otherwise, woken say, was answered 1: it is done as it
    // said. Otherwise the client went on as woken, and one woken for
    // nothing parked again and stayed blocked. It is sent under the
    // list's lock (`ClientRegistry::unblock`), so by now it is in the
    // channel.
    let unblocked = if unblockable {
        unblock_rx.try_recv().ok()
    } else {
        None
    };
    let delivery = match unblocked {
        Some(how) => {
            waiter.interrupted.unblocked_with_error =
                how == crate::commands::blocking::Unblock::Error;
            waiter.interrupted.role_changed = how == crate::commands::blocking::Unblock::RoleChange;
            None
        }
        None => delivery,
    };
    slot.hold_count(counted);
    // Woken, or unblocked otherwise, at the moment this node became a
    // replica: ended as the sweep ends it.
    if !waiter.interrupted.gone
        && !only_a_moment
        && crate::commands::blocking::ended_by_role_change(
            park_epoch,
            refused_on_replica,
            waiter.repl_state,
        )
    {
        waiter.interrupted.unblocked_with_error = false;
        waiter.interrupted.role_changed = true;
    }
    // However it ended, the command is dispatched again: with what it was
    // waiting for, or as if its time had run out — which is also how it
    // leaves the line it was standing in — or, its client gone or the role
    // changed, only to leave that line, taking nothing: a look made as if
    // its time had run out could take an element, on a node that is a
    // master again by then, and the reply that carried it is not sent.
    // Unblocked with an error, it takes nothing either: its reply is
    // `-UNBLOCKED`, and an element popped for it would be lost (#758).
    if waiter.interrupted.gone
        || waiter.interrupted.role_changed
        || waiter.interrupted.unblocked_with_error
    {
        slot.set_gone(block_state);
    } else {
        slot.set_pending(delivery, block_state);
    }
    Ok(())
}

/// Wait, for a command that found a script on one of its hash tags
/// (`blocking::hold_for_tags`), for the turns of those tags, asleep: the
/// thread serves its other connections meanwhile (#882). What this
/// connection sent behind the command waits with it, as behind a blocking
/// command: it is read, and run after it. The replies before it go out
/// first, as before a blocking command's wait.
///
/// `Ok(())`: the command is to be dispatched again, holding the turns
/// (`BlockingSlot::hold_tag_turns`), or, its client gone while it was a
/// blocking command's resume, only to leave the line it stood in. `Err`:
/// its client went, and nothing is to run for it.
///
/// The client is not listed as blocked: it waits for no key and no time,
/// `CLIENT UNBLOCK` has nothing to end, and a script is a moment, as the
/// command's own run would have been.
#[cfg(feature = "lua")]
async fn wait_for_tags<S, R>(
    busy: crate::tag_locks::TagsBusy,
    slot: &mut crate::commands::blocking::BlockingSlot,
    writer: &Arc<Mutex<tokio::io::WriteHalf<S>>>,
    combined: &mut Vec<u8>,
    subscriptions: Option<&crate::pubsub::Subscriptions>,
    waiter: &mut Waiter<'_, R>,
    limit: HardLimit,
) -> Result<(), Vec<u8>>
where
    S: AsyncWrite + Unpin + Send + 'static,
    R: tokio::io::AsyncRead + Unpin + Send,
{
    // A resume sent back keeps what its wait produced, as one a pause sends
    // back does.
    slot.held_by_pause();
    let turns = crate::tag_locks::command_turns(&busy);
    if let Some(turns) =
        asleep_until(turns, false, writer, combined, subscriptions, waiter, limit).await
    {
        slot.hold_tag_turns(turns);
        return Ok(());
    }
    waiter.interrupted.gone = true;
    if slot.resuming() {
        // A blocking command's resume: dispatched once more, only to leave
        // its line (`BlockingSlot::make_gone`), which takes the locks
        // without waiting off the thread.
        slot.make_gone();
        return Ok(());
    }
    slot.release_count();
    Err(Vec::new())
}

/// For a command sent back to wait off its thread: send the replies before
/// it, and then wait, asleep, for `until`, reading what the client sends
/// meanwhile, to be run after the command. `None` if the client went, was
/// killed, or sent more than its query buffer may hold, meanwhile: nothing
/// is to run for it.
///
/// `a_moment`: the command waits for this node's own work, not for others, and
/// goes on as if it had not waited. A client that has shut its sending side
/// is owed its replies, and what is more than its query buffer may hold stays
/// on the socket meanwhile.
async fn asleep_until<S, R, F>(
    until: F,
    a_moment: bool,
    writer: &Arc<Mutex<tokio::io::WriteHalf<S>>>,
    combined: &mut Vec<u8>,
    subscriptions: Option<&crate::pubsub::Subscriptions>,
    waiter: &mut Waiter<'_, R>,
    limit: HardLimit,
) -> Option<F::Output>
where
    S: AsyncWrite + Unpin + Send + 'static,
    R: tokio::io::AsyncRead + Unpin + Send,
    F: std::future::Future,
{
    let flushed = if combined.is_empty() {
        Ok(())
    } else {
        let mut flush = std::pin::pin!(write_tcp_batch(writer, combined));
        match std::future::poll_fn(|cx| std::task::Poll::Ready(flush.as_mut().poll(cx))).await {
            std::task::Poll::Ready(flushed) => flushed,
            std::task::Poll::Pending => {
                read_while_writing(
                    flush,
                    waiter.reader,
                    ReadAhead {
                        carried: waiter.carried,
                        carried_from: waiter.carried_from,
                        held_elsewhere: waiter.held_elsewhere,
                    },
                    waiter.kill_rx,
                    waiter.activity,
                    limit,
                )
                .await
            }
        }
    };
    if flushed.is_err() {
        combined.clear();
        return None;
    }
    if let Some(subs) = subscriptions {
        subs.flushed();
    }
    tokio::pin!(until);
    let mut temp = [0u8; 4096];
    let mut reading = true;
    loop {
        tokio::select! {
            done = &mut until => return Some(done),
            read = waiter.reader.read(&mut temp), if reading => match read {
                Ok(0) if a_moment => reading = false,
                Ok(n) if n > 0 => {
                    crate::stats::TOTAL_NET_INPUT_BYTES.fetch_add(n as u64, Ordering::Relaxed);
                    crate::stats::record_read();
                    waiter.carried.extend_from_slice(&temp[..n]);
                    waiter.activity.touch();
                    if carried_too_much(
                        waiter.held_elsewhere,
                        waiter.carried,
                        waiter.carried_from,
                        waiter.activity,
                    ) {
                        if !a_moment {
                            return None;
                        }
                        reading = false;
                    }
                }
                _ => return None,
            },
            _ = &mut *waiter.kill_rx => return None,
        }
    }
}

/// Wait, for an `EXEC` that found scripts running beside others
/// (`tag_locks::exec_alone`), until none does, asleep: the thread serves
/// its other connections meanwhile, and what this connection sent behind
/// the `EXEC` waits behind it (#882). The `EXEC` is then dispatched again,
/// whole, holding `waits`. `None`: its client went, and it does not run.
#[cfg(feature = "lua")]
async fn exec_waits_for_scripts<W, S, R>(
    waits: W,
    writer: &Arc<Mutex<tokio::io::WriteHalf<S>>>,
    combined: &mut Vec<u8>,
    subscriptions: Option<&crate::pubsub::Subscriptions>,
    waiter: &mut Waiter<'_, R>,
    limit: HardLimit,
) -> Option<W>
where
    W: std::borrow::Borrow<crate::tag_locks::ExecWaits>,
    S: AsyncWrite + Unpin + Send + 'static,
    R: tokio::io::AsyncRead + Unpin + Send,
{
    let done = crate::tag_locks::scripts_beside_done_then(waits.borrow());
    asleep_until(done, false, writer, combined, subscriptions, waiter, limit).await?;
    Some(waits)
}

/// Wait, for a script sent back (`lua_vm_blocking::ScriptWait`), as
/// [`exec_waits_for_scripts`] does for an `EXEC`: for the scripts running
/// beside others, or for its keys' values on disk.
#[cfg(feature = "lua")]
async fn script_waits_for<S, R>(
    wait: crate::lua_vm_blocking::ScriptWait,
    writer: &Arc<Mutex<tokio::io::WriteHalf<S>>>,
    combined: &mut Vec<u8>,
    subscriptions: Option<&crate::pubsub::Subscriptions>,
    waiter: &mut Waiter<'_, R>,
    limit: HardLimit,
) -> Option<crate::lua_vm_blocking::ScriptWait>
where
    S: AsyncWrite + Unpin + Send + 'static,
    R: tokio::io::AsyncRead + Unpin + Send,
{
    use crate::lua_vm_blocking::ScriptWait;
    match wait {
        ScriptWait::Beside(waits, pins) => {
            exec_waits_for_scripts(waits, writer, combined, subscriptions, waiter, limit)
                .await
                .map(|waits| ScriptWait::Beside(waits, pins))
        }
        ScriptWait::Disk(reads) => {
            let done = reads.done();
            asleep_until(done, true, writer, combined, subscriptions, waiter, limit)
                .await
                .map(ScriptWait::Read)
        }
        ScriptWait::Read(_) => Some(wait),
    }
}

/// What a wait, or a write that keeps reading, holds of a client's input:
/// `carried`, what has been read ahead for the parser; `carried_from`, the
/// prefix of it already moved on into `buffer`; and `held_elsewhere`, the
/// unread bytes `buffer` holds besides — what `carried_too_much` binds
/// together (#869).
pub(crate) struct ReadAhead<'a> {
    pub(crate) carried: &'a mut Vec<u8>,
    pub(crate) carried_from: usize,
    pub(crate) held_elsewhere: usize,
}

/// Whether the client has gone, as far as its socket says now, without
/// waiting for anything: asked of the kernel where there is a socket to ask
/// (`socket_fd`), which knows before the runtime's reactor has taken the
/// event in; otherwise of the stream, by reading what the client has sent
/// into `carried`, as the wait reads it, up to its end if that has arrived.
fn gone_by_now<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut R,
    read_ahead: ReadAhead<'_>,
    activity: &crate::client_registry::Activity,
    socket_fd: Option<i32>,
) -> bool {
    // The kernel's word, where it can be had, is enough: what the client has
    // sent stays for the connection to read.
    if socket_fd.is_some() {
        return socket_says_gone(socket_fd);
    }
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let mut temp = [0u8; 4096];
    loop {
        let mut read = tokio::io::ReadBuf::new(&mut temp);
        match std::pin::Pin::new(&mut *reader).poll_read(&mut cx, &mut read) {
            std::task::Poll::Pending => return false,
            std::task::Poll::Ready(Ok(())) if !read.filled().is_empty() => {
                let n = read.filled().len();
                crate::stats::TOTAL_NET_INPUT_BYTES.fetch_add(n as u64, Ordering::Relaxed);
                crate::stats::record_read();
                read_ahead.carried.extend_from_slice(read.filled());
                activity.touch();
                if carried_too_much(
                    read_ahead.held_elsewhere,
                    read_ahead.carried,
                    read_ahead.carried_from,
                    activity,
                ) {
                    return true;
                }
            }
            std::task::Poll::Ready(_) => return true,
        }
    }
}

/// Resolves once the client has gone — closed its connection, or been
/// killed — and never while it is there. What it sends meanwhile is kept in
/// `carried`, to be run after what the connection is waiting on. For the
/// waits that are not a blocking command's (which watches the same way, in
/// `park_blocking`): `WAIT`, `WAITAOF`, a pause, which a client that has
/// gone must not be left in, nor have its command run after it.
///
/// Boxed, so that it is polled out of line, as `server_uring::unless_gone`
/// is: the connection's own future, which every command goes through, is
/// compiled as it was without it.
fn until_gone<'a, R: tokio::io::AsyncRead + Unpin + Send>(
    reader: &'a mut R,
    read_ahead: ReadAhead<'a>,
    kill_rx: &'a mut crate::client_registry::KillRx,
    activity: &'a crate::client_registry::Activity,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
    Box::pin(async move {
        let mut temp = [0u8; 4096];
        loop {
            tokio::select! {
                read = reader.read(&mut temp) => match read {
                    Ok(n) if n > 0 => {
                        crate::stats::TOTAL_NET_INPUT_BYTES.fetch_add(n as u64, Ordering::Relaxed);
                        crate::stats::record_read();
                        read_ahead.carried.extend_from_slice(&temp[..n]);
                        activity.touch();
                        if carried_too_much(
                            read_ahead.held_elsewhere,
                            read_ahead.carried,
                            read_ahead.carried_from,
                            activity,
                        ) {
                            return;
                        }
                    }
                    _ => return,
                },
                _ = &mut *kill_rx => return,
            }
        }
    })
}

/// `write`, a batch of replies being written, with what the client sends
/// meanwhile read into `carried`, to be run after it (#865). A client that
/// sends a whole pipeline before it reads a reply (redis-py's pipeline does)
/// is still sending when its first replies fill the socket: if the
/// connection stopped reading until they were written, each side would wait
/// for the other for good. An error, which closes the client, past
/// `client-query-buffer-limit` or `limit`, or on a `CLIENT KILL`.
///
/// Boxed, so that it is polled out of line, as `until_gone` is: the
/// connection's own write goes here only once it has not finished at once.
fn read_while_writing<'a, R: tokio::io::AsyncRead + Unpin + Send>(
    mut write: std::pin::Pin<
        &'a mut (dyn std::future::Future<Output = std::io::Result<()>> + Send + 'a),
    >,
    reader: &'a mut R,
    read_ahead: ReadAhead<'a>,
    kill_rx: &'a mut crate::client_registry::KillRx,
    activity: &'a crate::client_registry::Activity,
    mut limit: HardLimit,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = std::io::Result<()>> + Send + 'a>> {
    Box::pin(async move {
        let mut reading = true;
        loop {
            // Straight into `carried`, with a read's room (`READ_BUFFER`).
            let spare = read_ahead.carried.capacity() - read_ahead.carried.len();
            if reading && spare < READ_BUFFER {
                read_ahead.carried.reserve(READ_BUFFER);
            }
            tokio::select! {
                written = &mut write => return written,
                read = reader.read_buf(&mut *read_ahead.carried), if reading => match read {
                    Ok(n) if n > 0 => {
                        crate::stats::TOTAL_NET_INPUT_BYTES.fetch_add(n as u64, Ordering::Relaxed);
                        crate::stats::record_read();
                        activity.touch();
                        activity.note_read(n);
                        if carried_too_much(
                            read_ahead.held_elsewhere,
                            read_ahead.carried,
                            read_ahead.carried_from,
                            activity,
                        ) {
                            return Err(std::io::Error::other("client-query-buffer-limit"));
                        }
                        if limit.over_after(n) {
                            return Err(std::io::Error::other("client-output-buffer-limit"));
                        }
                    }
                    // The client's end, or an error: the next read after the
                    // write sees it again.
                    _ => reading = false,
                },
                _ = &mut *kill_rx => return Err(std::io::Error::other("CLIENT KILL")),
            }
        }
    })
}

/// The hard output limit a connection reading ahead (`read_while_writing`
/// here, and `server_uring`'s) holds a client to: Redis runs what it reads,
/// so a client that sends and never reads has replies over that limit, and
/// is closed, long before its query buffer reaches
/// `client-query-buffer-limit`. Here what is read ahead is not run yet, and
/// counts against the limit as it is read.
pub(crate) struct HardLimit {
    class: crate::output_limits::Class,
    /// `client-output-buffer-limit`'s hard limit for `class`; 0 for none.
    bytes: u64,
    /// The replies waiting to be written, and what was read ahead before
    /// and has not run yet.
    owed: usize,
    client_id: u64,
}

impl HardLimit {
    pub(crate) fn new(
        limits: &crate::output_limits::OutputLimits,
        subscribed: bool,
        owed: usize,
        client_id: u64,
    ) -> HardLimit {
        use crate::output_limits::Class;
        let class = if subscribed {
            Class::PubSub
        } else {
            Class::Normal
        };
        HardLimit {
            class,
            bytes: limits.get(class).hard,
            owed,
            client_id,
        }
    }

    /// Whether `n` more bytes read ahead take the client to the limit: it is
    /// then counted as closed for it, and is to be closed.
    pub(crate) fn over_after(&mut self, n: usize) -> bool {
        self.owed += n;
        if self.bytes == 0 || (self.owed as u64) < self.bytes {
            return false;
        }
        crate::output_limits::note_disconnect(self.client_id, self.class, self.owed as u64);
        true
    }
}

/// What [`write_value`] needs of a connection.
struct ValueReply<'a, S, R> {
    writer: &'a Arc<Mutex<tokio::io::WriteHalf<S>>>,
    /// The replies before the value and the line that begins its own.
    out_buf: &'a mut Vec<u8>,
    limits: &'a crate::output_limits::OutputLimits,
    subscriptions: Option<&'a crate::pubsub::Subscriptions>,
    reader: &'a mut R,
    kill_rx: &'a mut crate::client_registry::KillRx,
    carried: &'a mut Vec<u8>,
    carried_from: usize,
    held_elsewhere: usize,
    /// What was read ahead and has not run.
    owed: usize,
    activity: &'a crate::client_registry::Activity,
    client_id: u64,
}

/// Write a `GET`'s reply with its value from where it is: see
/// `server_uring::write_value`.
async fn write_value<S, R>(value: crate::types::SharedBytes, at: ValueReply<'_, S, R>) -> bool
where
    S: AsyncWrite + Unpin + Send,
    R: tokio::io::AsyncRead + Unpin + Send,
{
    // The command has run: a pause that let it go does not wait for its client
    // to read the reply.
    crate::pause::went_on(at.client_id);
    let waiting = crate::big_reply::len(at.out_buf, &value);
    crate::stats::TOTAL_NET_OUTPUT_BYTES.fetch_add(waiting as u64, Ordering::Relaxed);
    crate::stats::record_write();
    at.activity.note_flush(waiting, at.activity.commands_run());
    at.activity.set_reply_output(waiting);
    let written = {
        let before: &[u8] = at.out_buf;
        let write = std::pin::pin!(async {
            let mut writer = at.writer.lock().await;
            crate::big_reply::write(&mut *writer, before, &value).await
        });
        let limit = HardLimit::new(
            at.limits,
            at.subscriptions.is_some(),
            waiting + at.owed,
            at.client_id,
        );
        read_while_writing(
            write,
            at.reader,
            ReadAhead {
                carried: at.carried,
                carried_from: at.carried_from,
                held_elsewhere: at.held_elsewhere,
            },
            at.kill_rx,
            at.activity,
            limit,
        )
        .await
    };
    at.activity.set_reply_output(0);
    at.out_buf.clear();
    // Nor is one kept that grew to hold a large reply before this one.
    if at.out_buf.capacity() > BIG_BUFFER {
        *at.out_buf = Vec::with_capacity(8192);
    }
    if at.carried.is_empty() {
        // The room it was read ahead into, if nothing came.
        *at.carried = Vec::new();
    }
    if let Some(subs) = at.subscriptions {
        subs.flushed();
    }
    written.is_ok()
}

/// What a connection lends its parked command: the means of noticing that
/// the wait should end early.
struct Waiter<'a, R> {
    reader: &'a mut R,
    /// What the client sent while the command waited, to be parsed after it.
    carried: &'a mut Vec<u8>,
    /// The prefix of `carried` already moved into `buffer` when the wait
    /// began, and the unread bytes `buffer` holds: what the
    /// query-buffer limit counts besides what the wait reads.
    carried_from: usize,
    held_elsewhere: usize,
    kill_rx: &'a mut crate::client_registry::KillRx,
    client_registry: &'a crate::client_registry::ClientRegistry,
    client_id: u64,
    interrupted: &'a mut crate::commands::blocking::Interrupted,
    /// The waiting connection's activity, so bytes that arrive while it waits
    /// restart its idle clock just as the main loop's reads do.
    activity: &'a crate::client_registry::Activity,
    /// The socket underneath, if there is one to ask (see `socket_says_gone`).
    socket_fd: Option<i32>,
    /// Whether this node is a replica now: a wait a replica refuses ends
    /// on a demotion (#591).
    repl_state: &'a crate::replication::ReplState,
}

/// A connection's buffer that has grown past this is given back once it is
/// empty, rather than kept.
const BIG_BUFFER: usize = 256 * 1024;

/// What a read gets room for: small, as idle connections hold it.
const READ_SIZE: usize = 4 * 1024;
/// The most a read brings, and what a full read grows the buffer to; also
/// the room a read made while replies wait gets (`read_while_writing`), and
/// what a turn runs of what was read ahead. Reads of 4 KiB there answered a
/// long pipeline of small commands a few hundred bytes at a time: segments
/// so small that a client with a small receive buffer filled it with their
/// overhead, and it and the server then waited for each other for good.
const READ_BUFFER: usize = 32 * 1024;
/// Turns in a row that did not need more than `READ_SIZE` of the buffer
/// before a grown, empty one goes back to `READ_SIZE`. A turn needs more
/// when its read fills its room, when the buffer holds more than
/// `READ_SIZE` after the read, or when a request is still partly held at
/// the turn's end: a client whose requests arrive across several small
/// reads, or that sends a pipelined burst between a few single commands,
/// keeps the size it uses from one to the next. A quiet client gets it back
/// sooner, from the idle timer below.
const UNUSED_TURNS: u32 = 16;

/// Write `bytes` whole, and hand them to the kernel whole. A TLS stream takes
/// bytes into a buffer of its own and says they are written when the socket
/// has no room for them, or when the task has used up its turn: what is left
/// there goes out with the next write, which for the last reply does not come.
/// Nothing for a TCP stream, whose flush does nothing.
pub(crate) async fn write_whole<W>(to: &mut W, bytes: &[u8]) -> std::io::Result<()>
where
    W: AsyncWrite + Unpin + ?Sized,
{
    to.write_all(bytes).await?;
    to.flush().await
}

/// Whether a stream may keep bytes it says are written, until it is flushed:
/// every one but the plain one. Known when this is compiled.
#[inline(always)]
fn keeps_bytes<S: 'static>() -> bool {
    std::any::TypeId::of::<S>() != std::any::TypeId::of::<TcpStream>()
}

/// What `reader` has for `buffer`, read into its spare room, which is not
/// none; how much it was.
#[inline]
fn poll_read_into<R: AsyncRead + Unpin>(
    reader: &mut R,
    cx: &mut std::task::Context<'_>,
    buffer: &mut Vec<u8>,
) -> std::task::Poll<std::io::Result<usize>> {
    let mut room = tokio::io::ReadBuf::uninit(buffer.spare_capacity_mut());
    std::task::ready!(std::pin::Pin::new(reader).poll_read(cx, &mut room))?;
    let read = room.filled().len();
    // SAFETY: `read` bytes of the spare room have been filled in.
    unsafe { buffer.set_len(buffer.len() + read) };
    std::task::Poll::Ready(Ok(read))
}

/// A batch of replies whose first write did not take all of it: the socket's
/// writer, if it was free, held from that write on, and how much is written.
type BegunWrite<'a, S> = (
    Option<tokio::sync::MutexGuard<'a, tokio::io::WriteHalf<S>>>,
    usize,
);

/// Write a response batch where that takes one write, which nearly every
/// batch does: `None` once it is written. What is left otherwise is for
/// [`write_rest`].
#[inline]
fn write_at_once<'a, S>(
    w: &'a Mutex<tokio::io::WriteHalf<S>>,
    held: Option<tokio::sync::MutexGuard<'a, tokio::io::WriteHalf<S>>>,
    combined: &mut Vec<u8>,
    cx: &mut std::task::Context<'_>,
) -> std::io::Result<Option<BegunWrite<'a, S>>>
where
    S: AsyncWrite + Unpin + Send + 'static,
{
    use std::task::Poll;
    if combined.is_empty() {
        return Ok(None);
    }
    crate::stats::TOTAL_NET_OUTPUT_BYTES.fetch_add(combined.len() as u64, Ordering::Relaxed);
    crate::stats::record_write();
    let Some(mut held) = held.or_else(|| w.try_lock().ok()) else {
        return Ok(Some((None, 0)));
    };
    match std::pin::Pin::new(&mut *held).poll_write(cx, combined) {
        Poll::Ready(Ok(n)) if n == combined.len() => {
            if keeps_bytes::<S>() {
                match std::pin::Pin::new(&mut *held).poll_flush(cx) {
                    Poll::Ready(flushed) => flushed?,
                    Poll::Pending => return Ok(Some((Some(held), n))),
                }
            }
            drop(held);
            batch_written(combined);
            Ok(None)
        }
        Poll::Ready(Ok(0)) => Err(std::io::ErrorKind::WriteZero.into()),
        Poll::Ready(Ok(n)) => Ok(Some((Some(held), n))),
        Poll::Ready(Err(e)) => Err(e),
        Poll::Pending => Ok(Some((Some(held), 0))),
    }
}

/// What [`write_at_once`] left of a batch.
async fn write_rest<S>(
    w: &Mutex<tokio::io::WriteHalf<S>>,
    (held, written): BegunWrite<'_, S>,
    combined: &mut Vec<u8>,
) -> std::io::Result<()>
where
    S: AsyncWrite + Unpin + Send + 'static,
{
    let mut held = match held {
        Some(held) => held,
        None => w.lock().await,
    };
    write_whole(&mut *held, &combined[written..]).await?;
    batch_written(combined);
    Ok(())
}

/// The replies' buffer once they are written: empty, and not kept if it grew
/// to hold one large reply.
#[inline]
fn batch_written(combined: &mut Vec<u8>) {
    combined.clear();
    if combined.capacity() > BIG_BUFFER {
        *combined = Vec::with_capacity(8192);
    }
}

/// Write one response batch straight to TCP (normal client hot path).
#[inline]
async fn write_tcp_batch<S>(
    w: &Arc<Mutex<tokio::io::WriteHalf<S>>>,
    combined: &mut Vec<u8>,
) -> Result<(), std::io::Error>
where
    S: AsyncWrite + Unpin + Send + 'static,
{
    if combined.is_empty() {
        return Ok(());
    }
    crate::stats::TOTAL_NET_OUTPUT_BYTES.fetch_add(combined.len() as u64, Ordering::Relaxed);
    crate::stats::record_write();
    let mut g = w.lock().await;
    g.write_all(combined).await?;
    // As `write_whole`; known when this is compiled, for the plain stream.
    if keeps_bytes::<S>() {
        g.flush().await?;
    }
    batch_written(combined);
    Ok(())
}

/// Write a subscribed connection's messages as they arrive. Ends when the
/// connection's subscriptions do, which stops it.
fn spawn_pubsub_forwarder<S>(
    writer: Arc<Mutex<tokio::io::WriteHalf<S>>>,
    mut outbox: crate::pubsub::Outbox,
    client_registry: crate::client_registry::ClientRegistry,
    client_id: u64,
) -> tokio::task::JoinHandle<()>
where
    S: AsyncWrite + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        while let Some(mut batch) = outbox.next().await {
            let mut g = writer.lock().await;
            // With the writer held: see `Batch::encode`.
            let frames = batch.encode(client_registry.get_resp(client_id));
            if frames.is_empty() {
                continue;
            }
            crate::stats::TOTAL_NET_OUTPUT_BYTES.fetch_add(frames.len() as u64, Ordering::Relaxed);
            crate::stats::record_write();
            if write_whole(&mut *g, &frames).await.is_err() {
                break;
            }
            batch.written(frames);
        }
    })
}

/// A connection's subscriptions, made at its first SUBSCRIBE, with the task
/// that writes its messages.
fn open_subscriptions<S>(
    pubsub: &crate::pubsub::PubSubHub,
    client_registry: &crate::client_registry::ClientRegistry,
    client_id: u64,
    writer: &Arc<Mutex<tokio::io::WriteHalf<S>>>,
) -> crate::pubsub::Subscriptions
where
    S: AsyncWrite + Unpin + Send + 'static,
{
    let (mut subs, outbox) = crate::pubsub::connect(pubsub, Arc::clone(client_registry), client_id);
    subs.forwarded_by(spawn_pubsub_forwarder(
        Arc::clone(writer),
        outbox,
        Arc::clone(client_registry),
        client_id,
    ));
    subs
}

/// A connection made a monitor, with the task that writes what it is shown.
fn start_monitoring<S>(
    monitor_registry: &crate::monitor::SharedMonitorRegistry,
    client_registry: &crate::client_registry::ClientRegistry,
    client_id: u64,
    pubsub: &crate::pubsub::PubSubHub,
    writer: &Arc<Mutex<tokio::io::WriteHalf<S>>>,
) -> crate::monitor::Monitoring
where
    S: AsyncWrite + Unpin + Send + 'static,
{
    let (mut monitoring, mut outbox) = crate::monitor::connect(
        monitor_registry,
        Arc::clone(client_registry),
        client_id,
        pubsub.shared_limits(),
    );
    let writer = Arc::clone(writer);
    monitoring.forwarded_by(tokio::spawn(async move {
        while let Some(lines) = outbox.next().await {
            let mut g = writer.lock().await;
            crate::stats::TOTAL_NET_OUTPUT_BYTES.fetch_add(lines.len() as u64, Ordering::Relaxed);
            crate::stats::record_write();
            if write_whole(&mut *g, &lines).await.is_err() {
                break;
            }
            drop(g);
            outbox.written(lines);
        }
    }));
    monitoring
}

/// Replica / monitor: channel-fed writer multiplexes onto `writer`.
fn spawn_mux_to_socket<S>(
    writer: Arc<Mutex<tokio::io::WriteHalf<S>>>,
    mut resp_rx: mpsc::Receiver<Vec<u8>>,
) -> tokio::task::JoinHandle<()>
where
    S: AsyncWrite + Unpin + Send + 'static,
{
    // A frame this large (a full sync's payload, as large as the dataset) is
    // written as it is. Copied into the buffer, it was the dataset twice
    // over, and the buffer kept that size for as long as the replica stayed
    // connected: memory counted against `maxmemory`, which evictions could
    // not give back (#284).
    const WRITTEN_AS_IS: usize = 1 << 20;
    /// A buffer grown past this by a burst of small frames is let go of.
    const BUFFER_KEPT: usize = 4 << 20;
    async fn write_out<S: AsyncWrite + Unpin>(
        writer: &Mutex<tokio::io::WriteHalf<S>>,
        bytes: &[u8],
    ) -> bool {
        crate::stats::TOTAL_NET_OUTPUT_BYTES.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        crate::stats::record_write();
        write_whole(&mut *writer.lock().await, bytes).await.is_ok()
    }
    tokio::spawn(async move {
        let mut out_buf = Vec::with_capacity(65536);
        'frames: while let Some(first) = resp_rx.recv().await {
            let mut next = Some(first);
            while let Some(r) = next.take() {
                if r.len() >= WRITTEN_AS_IS {
                    // In order: what came before it goes first.
                    if !out_buf.is_empty() {
                        if !write_out(&writer, &out_buf).await {
                            break 'frames;
                        }
                        out_buf.clear();
                    }
                    if !write_out(&writer, &r).await {
                        break 'frames;
                    }
                } else {
                    out_buf.extend_from_slice(&r);
                }
                next = resp_rx.try_recv().ok();
            }
            if !out_buf.is_empty() {
                if !write_out(&writer, &out_buf).await {
                    break;
                }
                out_buf.clear();
            }
            if out_buf.capacity() > BUFFER_KEPT {
                out_buf = Vec::with_capacity(65536);
            }
        }
    })
}

#[inline(always)]
fn now_us() -> u64 {
    // For measuring how long a command took, so: a clock that does not go
    // backwards. This was the wall clock, and the difference of two readings
    // of it — a panic in a debug build, and in a release build a command
    // logged as having taken five hundred thousand years, whenever the
    // system clock was set back between them.
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u64
}

/// Eligibility check for MULTI/EXEC's lock-held fast-apply path (see the EXEC arm in
/// `handle_client`). Returns the queued `(key, value)` pairs only when every queued command
/// is an unconditional `SET key value` (exactly 3 args) — the shape a WATCH+CAS retry loop
/// produces — there's at least one WATCHed key (nothing to protect otherwise), and neither
/// MONITOR nor CLIENT TRACKING is active (the fast path skips those side effects entirely
/// rather than risk getting them subtly wrong, so it declines instead when they matter).
/// Anything else falls back to the existing per-command dispatch loop, unchanged.
fn exec_fast_apply_sets(
    watched_keys_empty: bool,
    queue: &[Vec<Vec<u8>>],
) -> Option<Vec<(String, Vec<u8>)>> {
    if watched_keys_empty
        || crate::monitor::MONITOR_COUNT.load(Ordering::Relaxed) > 0
        || crate::tracking::TRACKING_CLIENT_COUNT.load(Ordering::Relaxed) > 0
    {
        return None;
    }
    queue
        .iter()
        .map(|cmd| {
            if cmd.len() == 3 && cmd[0].eq_ignore_ascii_case(b"SET") {
                std::str::from_utf8(&cmd[1])
                    .ok()
                    .map(|k| (k.to_string(), cmd[2].clone()))
            } else {
                None
            }
        })
        .collect()
}

thread_local! {
    /// The turns connections have had on this worker since it last had
    /// nothing to run.
    static TURNS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The turns after which this worker is busy ([`worker_is_busy`]): never,
    /// but for one that works alone.
    static BUSY_FROM: std::cell::Cell<u32> = const { std::cell::Cell::new(u32::MAX) };
    /// Where the state of the connection being polled begins, while one is
    /// ([`Connection`]).
    static STATE: std::cell::Cell<*const u8> = const { std::cell::Cell::new(std::ptr::null()) };
}

/// A thread of a runtime with one worker starts.
pub fn works_alone() {
    BUSY_FROM.set(32);
}

/// This worker has nothing to run, and is about to sleep.
pub fn worker_sleeps() {
    TURNS.set(0);
}

/// Whether this worker is its runtime's only one and has served many turns
/// without a sleep. Asked once a turn, which it counts.
#[inline(always)]
fn worker_is_busy() -> bool {
    let turns = TURNS.get();
    TURNS.set(turns.wrapping_add(1));
    turns >= BUSY_FROM.get()
}

/// Let what is ready on this worker run first.
#[inline(always)]
async fn after_the_ready() {
    let mut waited = false;
    std::future::poll_fn(|cx| {
        if std::mem::replace(&mut waited, true) {
            return std::task::Poll::Ready(());
        }
        // Woken while it runs, a task goes to the end of the worker's queue.
        cx.waker().wake_by_ref();
        std::task::Poll::Pending
    })
    .await;
}

/// A connection's task: as it is polled, where its state is is noted, for
/// [`ask_for_state`].
pub struct Connection<F>(pub F);

impl<F: std::future::Future> std::future::Future for Connection<F> {
    type Output = F::Output;

    #[inline]
    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<F::Output> {
        // SAFETY: the inner future is not moved out of `self`, which is
        // pinned.
        let task = unsafe { self.map_unchecked_mut(|connection| &mut connection.0) };
        STATE.set(std::ptr::from_ref(&*task).cast());
        let polled = task.poll(cx);
        STATE.set(std::ptr::null());
        polled
    }
}

/// Ask for the cache lines of the state of the connection being polled.
///
/// Between two requests of a client the other connections are served, and
/// with hundreds of them the state is no longer in the CPU's own caches: a
/// request reads and writes some 25 lines of it, one miss after another.
/// Asked for together the misses overlap, and most of them pass while the
/// kernel is asked for the request.
#[inline(always)]
fn ask_for_state() {
    /// The part of the state that a request uses: the rest, about a
    /// kilobyte, is for what waits.
    const USED: usize = 3 * 1024;
    let state = STATE.get();
    if state.is_null() {
        return;
    }
    let mut line = 0;
    while line < USED {
        commands::helpers::prefetch_line(state.wrapping_add(line));
        line += 64;
    }
}

/// Ask for the cache lines of `value`, up to `most` bytes of it.
#[inline(always)]
fn ask_for<T>(value: &T, most: usize) {
    let at = std::ptr::from_ref(value).cast::<u8>();
    let mut line = 0;
    while line < std::mem::size_of::<T>().min(most) {
        commands::helpers::prefetch_line(at.wrapping_add(line));
        line += 64;
    }
}

/// Ask for what the keys of the requests after the first in `requests`, up to
/// 16 requests in all, are found with: a pipeline's looks at its keys are then
/// not one miss after another. Returns how many bytes those requests take, 1
/// at least.
#[inline(never)]
pub fn ask_for_keys(requests: &[u8], db: &store::Db) -> usize {
    /// Keys in a shard: some 8,000 in the database, of 64 shards, which take
    /// about a megabyte with short values.
    const SMALL: usize = 128;
    resp::parse::next_keys(requests, 16, |key| {
        let shard = store::get_shard_of_bytes(db, key);
        // Not for a small table, which the CPU has in its own cache. Nor
        // waited for: a writer that has the shard goes first.
        if shard.key_count() >= SMALL
            && let Some(map) = shard.try_read()
        {
            map.ask_for(key);
        }
    })
    .max(1)
}

#[allow(clippy::too_many_arguments)]
// `'commands` is used only with Lua (an `EXEC` that waits for scripts).
#[cfg_attr(not(feature = "lua"), allow(unused_labels))]
pub async fn handle_client<S>(
    mut stream: S,
    store: store::Store,
    lastsave: Arc<RwLock<i64>>,
    aof_tx: crate::aof::AofTx,
    aof_enabled: bool,
    config: Arc<crate::config::Config>,
    started_at: Arc<Instant>,
    index_store: vector::IndexStore,
    dict_store: vector::DictStore,
    wait_table: Arc<crate::wait_table::WaitTable>,
    ts_index: store::SharedTsIndex,
    pubsub: PubSubHub,
    hub_tx: crate::replication::HubTx,
    repl_state: Arc<crate::replication::ReplState>,
    watch_registry: crate::watch::WatchRegistry,
    client_registry: crate::client_registry::ClientRegistry,
    peer_addr: String,
    acl_store: crate::acl::AclStore,
    acl_log: crate::acl::SharedAclLog,
    slowlog: crate::slowlog::SharedSlowLog,
    latency: crate::latency::SharedLatencyTracker,
    compaction_tx: crate::vector::CompactionTx,
    cluster_state: Arc<crate::cluster::ClusterState>,
    monitor_registry: crate::monitor::SharedMonitorRegistry,
    tracking_table: crate::tracking::TrackingTable,
) -> Result<(), Box<dyn std::error::Error>>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + PrepareIoStream + 'static,
{
    stream.prepare_io()?;
    // Which client address of a node this client is told in a cluster
    // (#847): its family does not change while it is connected.
    let peer_ipv6 = crate::cluster::is_ipv6_peer(&peer_addr);
    if let Some(denied) = crate::protected_mode::refusal(&acl_store, &peer_addr) {
        let _ = write_whole(&mut stream, denied).await;
        return Ok(());
    }

    // ── Client registry bookkeeping ──────────────────────────────────────
    let client_id = crate::client_registry::next_client_id();
    let (mut client_info, mut kill_rx) =
        crate::client_registry::ClientInfo::new(client_id, peer_addr.clone());
    // The socket's own address, as Redis shows it (#566): not the bind
    // setting, which can be 0.0.0.0.
    client_info.laddr = stream.local_address().map_or_else(
        || crate::config::host_port(&config.first_bind_ip(), config.port),
        |a| a.to_string(),
    );
    let activity = Arc::clone(&client_info.activity);
    let query_buffer = Arc::clone(&client_info.query_buffer);
    // `CLIENT REPLY`.
    let mut reply_gate = crate::client_registry::ReplyGate::default();
    client_registry.register(client_info);

    // However the connection ends — the client leaving, an error, a kill —
    // what was kept for it goes: the keys it was tracking, and its entry in
    // the registry (which is where a tracking client stops being counted).
    struct ClientGuard {
        id: u64,
        registry: crate::client_registry::ClientRegistry,
        tracking: crate::tracking::TrackingTable,
    }
    impl Drop for ClientGuard {
        fn drop(&mut self) {
            self.tracking.unregister_client(self.id);
            self.registry.unregister(self.id);
        }
    }
    let _guard = ClientGuard {
        id: client_id,
        registry: Arc::clone(&client_registry),
        tracking: Arc::clone(&tracking_table),
    };

    let socket_fd = stream.socket_fd();
    let (mut reader, writer) = split(stream);
    let writer = Arc::new(Mutex::new(writer));
    let listed_socket = socket_fd
        .map(|fd| crate::client_registry::ListedSocket::new(&client_registry, client_id, fd));

    // Push notifications (CLIENT TRACKING invalidations, etc.) need a dedicated
    // forwarder task so they are delivered immediately — not held until the next
    // client command arrives.
    let (push_tx, mut push_rx) =
        mpsc::channel::<Vec<u8>>(crate::client_registry::PUSH_QUEUE_FRAMES);
    client_registry.register_push_tx(client_id, push_tx.clone());
    let writer_for_push = Arc::clone(&writer);
    let push_forwarder = tokio::spawn(async move {
        while let Some(msg) = push_rx.recv().await {
            let mut g = writer_for_push.lock().await;
            crate::stats::TOTAL_NET_OUTPUT_BYTES.fetch_add(msg.len() as u64, Ordering::Relaxed);
            crate::stats::record_write();
            if write_whole(&mut *g, &msg).await.is_err() {
                break;
            }
        }
    });

    // ── Connection state ─────────────────────────────────────────────────
    let mut buffer = Vec::with_capacity(READ_SIZE);
    // Turns in a row that did not need more than `READ_SIZE` of the buffer
    // (see `UNUSED_TURNS`), and whether the last read filled its room.
    let mut unused_turns = 0u32;
    let mut last_read_full = false;
    let mut private_query_buffer = false;
    query_buffer.update(0, buffer.capacity(), private_query_buffer);
    let mut last_query_buffer_activity = Instant::now();
    let mut last_query_buffer_resize_check = Instant::now();
    let query_buffer_idle_resize_after =
        std::time::Duration::from_millis(config.query_buffer_idle_resize_after_ms);
    let mut query_buffer_peak = 0usize;
    let mut read_start = 0usize;
    // How far the request still arriving has been read.
    let mut progress = resp::parse::Progress::default();
    let mut selected_db: usize = 0;
    // This connection's subscriptions, while it has any. `None` otherwise, so
    // that a connection that never uses pub/sub allocates nothing for it.
    let mut subscriptions: Option<crate::pubsub::Subscriptions> = None;
    // The clock of `client-output-buffer-limit`'s soft limit, for its replies.
    let mut reply_limit = crate::output_limits::ReplyLimit::default();
    // Tracks whether the current authenticated user has a key/command restriction.
    // Drives RESTRICTED_KEY_CLIENTS/RESTRICTED_CMD_CLIENTS so handler.rs can
    // fast-exit on the common path. Kept in sync via acl::track_restriction_counters.
    // Declared before authenticated_user below because the implicit-default-user
    // path also needs to seed these from the "default" user's actual ACL rules.
    let mut restricted = crate::acl::Restricted::default();
    // The ACL as of when those flags were worked out; see `acl::ACL_EPOCH`.
    // Read first, so a change racing with the lookup below is noticed.
    let mut acl_epoch_seen = crate::acl::ACL_EPOCH.load(std::sync::atomic::Ordering::Relaxed);
    // None = not authenticated, Some(name) = authenticated as this user
    let mut authenticated_user: Option<String> = if crate::acl::default_user_is_open(&acl_store) {
        // Connections start implicitly authenticated as "default" when that
        // user needs no password — asked of the user table, where a password
        // from `--requirepass`, from the ACL file or from `ACL SETUSER` all
        // end up, and not of `--requirepass` alone -- but "default" is a real
        // ACL user and can carry
        // its own command/key restrictions (`ACL SETUSER default ... -flushall`).
        // Route through the same counter bookkeeping AUTH uses, or a restricted
        // default user's rules are silently never enforced for connections that
        // never explicitly call AUTH.
        if let Some(user) = acl_store.read().get("default") {
            crate::acl::track_restriction_counters(user, &mut restricted.key, &mut restricted.cmd);
        }
        Some("default".to_string())
    } else {
        None
    };

    use crate::commands::transaction::TxState;
    let mut tx = TxState::new();
    // A command of the batch being answered may have queued an AOF
    // record: its reply waits for it (see `aof::written`).
    let mut aof_wait = false;
    // While the AOF cannot be written: where `AOF_WRITTEN` stood when a
    // command that would be logged came, refused, most likely (see
    // `aof::note_logged_command`).
    let mut aof_refused_from: Option<u64> = None;
    let dirty_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // The replies of a turn. It grows with them and keeps that size, so a
    // connection that has sent nothing holds none.
    let mut combined = Vec::new();
    // Negotiated RESP protocol version, updated by HELLO. Kept as local connection
    // state (not read from client_registry per command) so execute_command's
    // per-command null-encoding check doesn't hit the shared client_registry lock
    // on every single command across every worker thread.
    let mut resp_version: u8 = 2;
    // Its top bit is `CLIENT NO-TOUCH` (`RESP_NO_TOUCH`): it goes into each
    // command's `Ctx::resp` with the protocol at no cost of its own, and is
    // read back from `client_registry` only after a `CLIENT` (#566). The
    // protocol is `resp_version & RESP_VERSION`.

    enum ConnectionHandoff {
        Replica {
            legacy_sync: bool,
            /// What the replica asked to continue from, if anything.
            psync: Option<crate::replication::PsyncRequest>,
        },
    }
    // `MONITOR` mode, while the connection is in it.
    let mut monitoring: Option<crate::monitor::Monitoring> = None;
    // What a search sent to a thread of its own runs with
    // (`deferred::run_search`): the connection as it is now.
    macro_rules! client_env {
        () => {
            crate::deferred::ClientExecEnv::snapshot(
                &store,
                &lastsave,
                crate::deferred::AofBridge::Tokio(aof_tx.clone()),
                &config,
                &started_at,
                &index_store,
                &dict_store,
                &wait_table,
                &ts_index,
                &pubsub,
                &hub_tx,
                &repl_state,
                &watch_registry,
                &client_registry,
                &acl_store,
                &acl_log,
                &slowlog,
                &latency,
                &compaction_tx,
                &cluster_state,
                &monitor_registry,
                &tracking_table,
                &peer_addr,
                client_id,
                resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0,
                authenticated_user.as_deref().unwrap_or("default"),
            )
        };
    }
    // What a script run for this connection is given: see where it is made.
    #[cfg(feature = "lua")]
    let mut lua_env: Option<crate::lua_vm_blocking::ClientExecEnv> = None;

    // What arrived while this connection waited, on a blocking command
    // (`park_blocking`) or for its replies to be written
    // (`read_while_writing`), with how much of it has been parsed; and how
    // a blocking command's wait was cut short.
    let mut carried: Vec<u8> = Vec::new();
    let mut carried_from = 0usize;
    // Bytes at `buffer`'s end not yet offered to the parser: `carried`'s
    // vector is handed to `buffer` whole when it is replayed — the same
    // bytes stay in the one allocation rather than being copied a chunk a
    // turn into a second, doubling, one — and a read's worth is offered a
    // turn, as a chunk moved a turn was (#865).
    let mut unpresented = 0usize;
    // The value of the request that is arriving, cut out of it and read into a
    // block of its own (`big_argument`); and `output_limits::ARGUMENT` while
    // there is one.
    let mut argument: Option<crate::types::SharedBytes> = None;
    let mut argument_due = 0u8;
    let mut interrupted = crate::commands::blocking::Interrupted::default();

    // After a `SHUTDOWN` that failed: what follows it in the buffer is read
    // before anything more is, and was not answered before it.
    let mut reparse = false;
    loop {
        let was_private_at_read = private_query_buffer;
        let skip_read = std::mem::take(&mut reparse);
        // Whether this turn's bytes were moved out of `carried`, already
        // held, rather than read: what is already held is not reserved for
        // again — `buffer` would reserve a request's full length while
        // `carried` still holds it, and the client would keep the two (#869).
        let mut fed_from_carried = false;
        if unpresented == 0 && carried.is_empty() && !skip_read {
            // Not needed past `READ_SIZE` lately: an empty, grown buffer goes
            // back to `READ_SIZE`.
            if unused_turns >= UNUSED_TURNS && buffer.is_empty() && buffer.capacity() > READ_SIZE {
                buffer = Vec::with_capacity(READ_SIZE);
                private_query_buffer = false;
                query_buffer.update(0, buffer.capacity(), private_query_buffer);
                // The replies' buffer too: empty, as every turn's replies
                // are written before the next turn reads.
                combined.shrink_to(READ_SIZE);
            }
            // First, so any room past `READ_SIZE` takes the capped read below.
            if buffer.capacity() - buffer.len() < READ_SIZE {
                buffer.reserve(READ_SIZE);
            }
            // Redis reclaims private query buffers from its client cron, and the
            // maintenance step below is the equivalent. It can only do anything
            // when the buffer is private and has spare capacity to reclaim, so
            // the timer arm is only built then; every other read — including
            // every read of a client that is not sitting on a private buffer —
            // races just the socket and `kill_rx`.
            // A grown buffer is given back too once empty and the client quiet.
            let should_maintain_query_buffer = (private_query_buffer
                || (buffer.is_empty() && buffer.capacity() > READ_SIZE))
                && buffer.capacity().saturating_sub(buffer.len())
                    > resp::parse::QUERY_BUFFER_MIN_SPARE_FOR_RESIZE;
            let room = buffer.capacity() - buffer.len();
            let n = if should_maintain_query_buffer {
                // After a read that filled its room, what follows is usually
                // there already, and is read without building the timer.
                // Only if nothing is does the timer wait, its idle clock
                // started now (a full read does not restart it): a client
                // that went quiet after a full read gets its buffer back as
                // after a short one.
                let mut read_at_once = None;
                if last_read_full && !private_query_buffer {
                    let mut capped = (&mut reader).take(READ_BUFFER as u64);
                    let mut read = std::pin::pin!(capped.read_buf(&mut buffer));
                    match std::future::poll_fn(|cx| std::task::Poll::Ready(read.as_mut().poll(cx)))
                        .await
                    {
                        std::task::Poll::Ready(result) => read_at_once = Some(result),
                        std::task::Poll::Pending => {
                            last_query_buffer_activity = Instant::now();
                        }
                    }
                }
                if let Some(result) = read_at_once {
                    match result? {
                        0 => break,
                        n => n,
                    }
                } else {
                    let resize_deadline = if private_query_buffer
                        && buffer.capacity() > resp::parse::QUERY_BUFFER_RESIZE_THRESHOLD
                    {
                        tokio::time::Instant::from_std(
                            last_query_buffer_resize_check
                                + resp::parse::QUERY_BUFFER_PEAK_SAMPLE_INTERVAL,
                        )
                    } else {
                        tokio::time::Instant::from_std(
                            last_query_buffer_activity
                                + query_buffer_idle_resize_after
                                + tokio::time::Duration::from_millis(10),
                        )
                    };
                    // A large argument leaves far more room than one turn should run.
                    let mut capped = (&mut reader).take(READ_BUFFER as u64);
                    tokio::select! {
                        // Normal case: data arrived from the client
                        result = capped.read_buf(&mut buffer) => {
                            match result? {
                                0 => break,
                                n => n,
                            }
                        }
                        // CLIENT KILL was called — close this connection immediately
                        _ = &mut kill_rx => {
                            // Send a final error so the client knows it was killed,
                            // then break. Redis sends no response on kill — we match that.
                            break;
                        }
                        // Tokio's socket read is cancellation-safe, so this deadline
                        // can be checked without abandoning an in-flight operation.
                        _ = tokio::time::sleep_until(resize_deadline) => {
                            let resized = if private_query_buffer {
                                resp::parse::resize_private_query_buffer_after(
                                    &mut buffer,
                                    read_start,
                                    &mut private_query_buffer,
                                    last_query_buffer_activity.elapsed(),
                                    query_buffer_idle_resize_after,
                                    query_buffer_peak,
                                    progress.minimum_capacity(),
                                )
                            } else {
                                // Grown only for bigger reads, and empty: back to `READ_SIZE`.
                                buffer = Vec::new();
                                true
                            };
                            if resized {
                                // A quiet client keeps no reply buffer
                                // either: what it is sent next grows one.
                                combined.shrink_to(0);
                                read_start = 0;
                                // Exactly a read's room: doubling would undo the trim.
                                buffer.reserve_exact(READ_SIZE);
                                query_buffer.update(
                                    buffer.len(),
                                    buffer.capacity().saturating_sub(buffer.len()),
                                    private_query_buffer,
                                );
                            }
                            query_buffer_peak = buffer
                                .len()
                                .saturating_sub(read_start)
                                .max(progress.minimum_capacity());
                            last_query_buffer_resize_check = Instant::now();
                            continue;
                        }
                    }
                }
            } else if room > READ_BUFFER {
                // More room than a turn should run: what is left of a
                // read-ahead's vector, handed over whole, with a request
                // still to complete in it.
                let mut capped = (&mut reader).take(READ_BUFFER as u64);
                tokio::select! {
                    result = capped.read_buf(&mut buffer) => {
                        match result? {
                            0 => break,
                            n => n,
                        }
                    }
                    _ = &mut kill_rx => break,
                }
            } else {
                // Whether the client was killed is asked once a turn, before its
                // bytes: a client that never stops sending is closed too.
                let mut woken = false;
                let read = std::future::poll_fn(|cx| {
                    // Woken: what this turn uses beside the task's own state is
                    // asked for before the kernel is asked for the request.
                    let again = std::mem::replace(&mut woken, true);
                    if again {
                        ask_for_state();
                        ask_for(&*activity, 256);
                        ask_for(&*query_buffer, 64);
                        ask_for(&*writer, 64);
                        commands::helpers::prefetch_line(combined.as_ptr());
                    } else if std::pin::Pin::new(&mut kill_rx).poll(cx).is_ready() {
                        return std::task::Poll::Ready(None);
                    }
                    match poll_read_into(&mut reader, cx, &mut buffer) {
                        std::task::Poll::Ready(read) => std::task::Poll::Ready(Some(read)),
                        // Woken with nothing to read: killed, it may be.
                        std::task::Poll::Pending if again => {
                            std::pin::Pin::new(&mut kill_rx).poll(cx).map(|_| None)
                        }
                        std::task::Poll::Pending => std::task::Poll::Pending,
                    }
                })
                .await;
                match read {
                    Some(read) => match read? {
                        0 => break,
                        n => n,
                    },
                    // CLIENT KILL was called: the connection is closed at
                    // once, with no reply, as in Redis.
                    None => break,
                }
            };
            // A full read means more is waiting: give the next one more room.
            if n == room && buffer.capacity() < READ_BUFFER {
                buffer.reserve(READ_BUFFER - buffer.len());
            }
            last_read_full = n == room;
            unused_turns = if last_read_full || buffer.len() > READ_SIZE {
                0
            } else {
                unused_turns.saturating_add(1)
            };
            // Bytes arrived from the socket: the client is active, so its idle
            // clock restarts. Once per read, not once per command — a pipeline
            // that arrives together is one interaction. The timer arm above
            // `continue`s, so it never reaches here.
            activity.touch();
            if was_private_at_read || (buffer.capacity() > READ_SIZE && !last_read_full) {
                last_query_buffer_activity = Instant::now();
            }
            crate::stats::TOTAL_NET_INPUT_BYTES
                .fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
            crate::stats::record_read();
            activity.note_read(n);
        } else if unpresented > 0 {
            // What `carried`'s vector was handed over as is offered on, a
            // read's worth a turn.
            fed_from_carried = true;
            unpresented = unpresented.saturating_sub(READ_BUFFER);
        } else if !carried.is_empty() {
            // A read's worth a turn, as the socket would have given it: what
            // one turn runs, and so the replies the output limit looks at
            // after it, is no more than a read brings (#865).
            fed_from_carried = true;
            if read_start == buffer.len() {
                // `carried`'s whole vector becomes the buffer when nothing
                // of the buffer's is still to run: the read ahead is then
                // replayed out of the allocation it was read into, rather
                // than copied a chunk a turn into a second one that doubles
                // its way up while `carried` still holds the same bytes.
                std::mem::swap(&mut buffer, &mut carried);
                read_start = carried_from;
                // The buffer's own allocation is not kept in `carried`
                // either: what the next wait reads grows its own.
                carried = Vec::new();
                carried_from = 0;
                unpresented = (buffer.len() - read_start).saturating_sub(READ_BUFFER);
            } else {
                let to = carried.len().min(carried_from + READ_BUFFER);
                buffer.extend_from_slice(&carried[carried_from..to]);
                carried_from = to;
                if carried_from == carried.len() {
                    carried = Vec::new();
                    carried_from = 0;
                } else if carried_from > carried.len() / 2 {
                    // What was moved out of `carried` is given back —
                    // capacity with it — in steps, rather than at the end
                    // (#869).
                    carried = carried.split_off(carried_from);
                    carried_from = 0;
                }
            }
        }
        query_buffer_peak = query_buffer_peak.max(buffer.len().saturating_sub(read_start));
        query_buffer.update(
            buffer.len().saturating_sub(read_start) + carried.len() - carried_from,
            buffer.capacity().saturating_sub(buffer.len()),
            private_query_buffer,
        );

        let mut parse_offset = read_start;
        let commands_before = activity.commands_run();
        let mut connection_handoff: Option<ConnectionHandoff> = None;
        let mut quit_requested = false;
        // A `SHUTDOWN` that went ahead: the shutdowns that had failed before
        // it, and whether its reply is not wanted.
        let mut shutdown_wait: Option<(u64, bool)> = None;
        // Outside the parse loop: a park in one turn hands its delivery to the
        // re-dispatch on the next turn.
        let mut blocking_slot = crate::commands::blocking::BlockingSlot::default();
        // An `EXEC` that waited for scripts running beside others, for its
        // dispatch again (`exec_waits_for_scripts`).
        #[cfg(feature = "lua")]
        let mut exec_waits: Option<crate::tag_locks::ExecWaits> = None;
        // An `EXEC` that waited for values on disk its commands need, for its
        // dispatch again: whether they are back.
        let mut exec_read: Option<std::io::Result<crate::store::promote::Pins>> = None;
        // A script that runs alone sent back to wait for the scripts running
        // beside others: what it waits with, for its dispatch again
        // (`lua_vm_blocking::run_lua_vm_blocking`).
        #[cfg(feature = "lua")]
        let mut script_waits: Option<crate::lua_vm_blocking::ScriptWait> = None;
        // What is due before the next command (`output_limits::REDISPATCH`,
        // `WATCH`). REDISPATCH: the next turn dispatches the command of this
        // one again: a parked command resumed, or a write a pause sent back
        // to be held. It is the same command: not recorded, settled or begun
        // again. WATCH: the replies have room to be over an output limit,
        // and are looked at before each command (#893).
        let mut due =
            crate::output_limits::due_at_turn_start(&combined, pubsub.limits()) | argument_due;
        // Closed for its output buffer between two commands of this turn.
        let mut output_limit_closed = false;

        // What the client sent that no request can begin with, if it did.
        let mut protocol_error: Option<String> = None;
        // `cmd` borrows `buffer` for the whole parse round: what it holds is
        // known only from here, kept as the requests read move what is in it
        // (`resp::parse::Lengths`). What was handed over from `carried` is
        // offered a read's worth a turn: commands start only before
        // `lengths.presented`, which a request that crosses it completes past
        // — as one a read ends within did.
        let mut lengths = resp::parse::Lengths {
            len: buffer.len(),
            presented: buffer.len() - unpresented,
            queued: buffer.len() + carried.len() - carried_from,
            free: buffer.capacity().saturating_sub(buffer.len()),
        };
        let was_private_query_buffer = private_query_buffer;
        // Write the reply `$response` of a `GET` and the value it left, with the
        // replies before it: see `write_value`. Not one that is not wanted
        // (`CLIENT REPLY OFF`): the line goes with the reply it begins. Nor one
        // to a client held to an output limit, which counts all the replies to
        // what one read brought: that one is built, as any other command's.
        macro_rules! write_value_left {
            ($value:ident, $response:ident, $consumed:ident) => {
                if pubsub.limits().any_for(subscriptions.is_some()) {
                    crate::big_reply::build(&mut $response, &$value);
                } else if !reply_gate.drops_reply() {
                    combined.append(&mut $response);
                    let goes_on = Box::pin(write_value(
                        $value,
                        ValueReply {
                            writer: &writer,
                            out_buf: &mut combined,
                            limits: pubsub.limits(),
                            subscriptions: subscriptions.as_ref(),
                            reader: &mut reader,
                            kill_rx: &mut kill_rx,
                            owed: carried.len() - carried_from + unpresented,
                            carried: &mut carried,
                            carried_from,
                            held_elsewhere: lengths.len - (parse_offset + $consumed),
                            activity: &activity,
                            client_id,
                        },
                    ))
                    .await;
                    if !goes_on {
                        // Nothing can follow a reply cut short.
                        output_limit_closed = true;
                        break;
                    }
                }
            };
        }
        let first_offset = parse_offset;
        let mut asked_to = 0usize;
        'commands: while parse_offset < lengths.presented
            && {
                if parse_offset != first_offset && parse_offset >= asked_to {
                    asked_to = parse_offset
                        + crate::server::ask_for_keys(&buffer[parse_offset..], &store[selected_db]);
                }
                true
            }
            && let Some((consumed, mut cmd)) = match if buffer.get(parse_offset) == Some(&b'*') {
                progress.next_resp_request(&mut buffer, parse_offset, authenticated_user.is_some())
            } else {
                progress.next_inline_request(&mut buffer, parse_offset, &mut lengths)
            } {
                Ok(request) => request,
                Err(e) => {
                    protocol_error = Some(e);
                    None
                }
            }
        {
            private_query_buffer |= progress.take_private_query_buffer();
            if cmd.is_empty() {
                parse_offset += consumed;
                query_buffer.update(
                    lengths.queued.saturating_sub(parse_offset),
                    lengths.free,
                    private_query_buffer,
                );
                continue;
            }
            query_buffer.update(
                lengths.queued.saturating_sub(parse_offset + consumed),
                lengths.free,
                private_query_buffer,
            );
            // The clients the commands before this one woke have looked, if
            // this one reads: it sees what they took (#42). A write does not
            // wait for them, and nor do the replies.
            if blocking_slot.settles_before(cmd[0])
                && let Some(settling) = blocking_slot.settle()
            {
                settling.await;
            }
            // ── QUIT ─────────────────────────────────────────────────────────
            // Reply +OK and close the connection. Handled in the connection
            // loop rather than the dispatch table because closing the socket
            // is a connection-level concern `execute_command` can't express.
            //
            // QUIT appeared in both the pre-auth allowlist and
            // `is_always_allowed_bytes` — the server treated it as special —
            // but had no dispatch arm anywhere, so it fell through to the
            // generic fallback, returned `-ERR unknown command`, and left the
            // connection open. A client pipelining `AUTH … / <cmd> / QUIT` got
            // a spurious trailing `-ERR` and then blocked until its own
            // client-side timeout.
            //
            // Anything pipelined after QUIT is intentionally not executed —
            // the connection is closing, which is what Redis does too.
            //
            // The `len() == 4` gate keeps this off the hot path: it rejects
            // GET/SET/DEL in a single compare, before the byte-wise loop.
            if cmd[0].len() == 4 && ascii_eq_ignore_case(cmd[0], b"QUIT") {
                combined.extend_from_slice(b"+OK\r\n");
                parse_offset += consumed;
                quit_requested = true;
                break;
            }
            // For `CLIENT LIST`'s `cmd=` and `db=`, and `tot-cmds`. Not again
            // for a blocked command dispatched once more with what it waited
            // for: it is one command.
            if due == 0 {
                if !blocking_slot.resuming() {
                    activity.record(&cmd, selected_db);
                }
            } else {
                // The value that was read into a block of its own.
                if due & crate::output_limits::ARGUMENT != 0 {
                    use crate::output_limits::{ARGUMENT, GIVEN, REDISPATCH};
                    if due & GIVEN != 0 && due & REDISPATCH == 0 {
                        // That command is over: this is another.
                        due &= !(ARGUMENT | GIVEN);
                        argument = None;
                        argument_due = 0;
                    } else if let (Some(block), Some(value)) = (&argument, cmd.get_mut(2)) {
                        *value = block;
                        blocking_slot.give_argument(block.clone());
                        due |= GIVEN;
                    }
                }
                // `client-output-buffer-limit`, after each reply once the
                // replies could be over it (#893): a client over its hard
                // limit is closed before this command runs, as Redis closes
                // it at the limit and one reply, and its replies are dropped.
                // What ran before is applied, and logged and replicated as
                // it ran; a transaction or a script is one command, and is
                // never cut in two. A reply `CLIENT REPLY OFF` or `SKIP`
                // drops is dropped first, and does not count; settling it
                // here leaves nothing for the settle below to do.
                if due & crate::output_limits::REDISPATCH == 0 {
                    reply_gate.settle(&mut combined);
                }
                if due & crate::output_limits::WATCH != 0
                    && reply_limit.closes_after_reply(
                        pubsub.limits(),
                        subscriptions.is_some(),
                        combined.len(),
                        client_id,
                    )
                {
                    output_limit_closed = true;
                    break;
                }
                if due & crate::output_limits::REDISPATCH == 0 && !blocking_slot.resuming() {
                    activity.record(&cmd, selected_db);
                }
            }
            crate::aof::note_logged_command(&cmd, &mut aof_wait, &mut aof_refused_from);
            // The command before this one is over: its reply is settled, and
            // what it left to tell tracking clients follows it.
            if due & crate::output_limits::REDISPATCH != 0 {
                due &= !crate::output_limits::REDISPATCH;
                // A `CLIENT REPLY SKIP` before it is for the dispatch that
                // replies, not used up by the one that did not.
                reply_gate.again(&combined);
            } else {
                reply_gate.settle(&mut combined);
                crate::tracking::after_command(
                    &tracking_table,
                    &client_registry,
                    client_id,
                    &activity,
                    &mut combined,
                );
                reply_gate.begin(&cmd, &mut combined);
            }
            // ── ACL changes reach connections that are already open ──────────────
            // One relaxed load per command when nothing has changed.
            if crate::acl::ACL_EPOCH.load(std::sync::atomic::Ordering::Relaxed) != acl_epoch_seen
                && !crate::acl::resync_connection(
                    &acl_store,
                    authenticated_user.as_deref(),
                    &mut acl_epoch_seen,
                    &mut restricted.key,
                    &mut restricted.cmd,
                )
            {
                // The user this connection authenticated as has been deleted.
                quit_requested = true;
                break;
            }
            // ── CLIENT PAUSE enforcement (async-safe) ────────────────────────────
            // Must be done here, not in execute_command, because std::thread::sleep
            // inside a tokio task blocks the worker thread and prevents UNPAUSE
            // from being processed on another connection.
            //
            // A client that goes while its command is held is let go, and the
            // command is not run: as in Redis, which goes on reading a client
            // a pause holds. A blocking pop run for it once the pause ended
            // would take an element for nobody (#384). Except the dispatch
            // that resumes a command that waited: that one runs, only to
            // leave the line it stood in and pass the turn on, and one whose
            // client has already gone is not held at all — it writes nothing.
            //
            // Boxed, and so polled out of line, as `until_gone` is.
            let _ran = if crate::pause::PAUSE_UNTIL_MS.load(std::sync::atomic::Ordering::Relaxed)
                != 0
                && !(blocking_slot.resuming() && (interrupted.gone || interrupted.role_changed))
            {
                // Held by a pause now, not by the scripts running beside others: what
                // a script sent back waited with holds back none of them meanwhile.
                #[cfg(feature = "lua")]
                if let Some(waits) = &script_waits {
                    waits.release();
                }
                // What a slot import's source sends behind this command while
                // it is held, the import's first one included, is read ahead
                // as the import's (`carried_too_much`).
                if crate::cluster::migration::applies_to_import(&cluster_state, &cmd, client_id) {
                    activity.set_import_source(true);
                }
                let gated: std::pin::Pin<
                    Box<
                        dyn std::future::Future<Output = Option<Option<crate::pause::Ran>>>
                            + Send
                            + '_,
                    >,
                > = Box::pin(crate::pause::gate(
                    &cmd,
                    &tx.queue,
                    client_id,
                    blocking_slot.holds_count(),
                    || {
                        until_gone(
                            &mut reader,
                            ReadAhead {
                                carried: &mut carried,
                                carried_from,
                                held_elsewhere: lengths.len - (parse_offset + consumed),
                            },
                            &mut kill_rx,
                            &activity,
                        )
                    },
                ));
                match gated.await {
                    // See the matching arm in `server_uring`: the gate may
                    // have kept a woken resume waiting, and its client gone.
                    Some(ran)
                        if blocking_slot.resuming()
                            && gone_by_now(
                                &mut reader,
                                ReadAhead {
                                    carried: &mut carried,
                                    carried_from,
                                    held_elsewhere: lengths.len - (parse_offset + consumed),
                                },
                                &activity,
                                socket_fd,
                            ) =>
                    {
                        blocking_slot.make_gone();
                        interrupted.gone = true;
                        ran
                    }
                    Some(ran) => ran,
                    None if blocking_slot.resuming() => {
                        blocking_slot.make_gone();
                        interrupted.gone = true;
                        None
                    }
                    None => {
                        quit_requested = true;
                        break;
                    }
                }
            } else {
                None
            };
            // ══════════════════════════════════════════════════════════════
            // FAST PATH — identical to v0.1.10: parse → execute → append.
            // Zero heap allocations for command name, zero string compares.
            // ══════════════════════════════════════════════════════════════
            // Read for each command — one atomic load — and not once per
            // connection: `CONFIG SET slowlog-log-slower-than` has to reach the
            // connections that are already open, the one that issued it included.
            let slowlog_enabled = slowlog.threshold_us() < u64::MAX;
            // A RESP2 connection with subscriptions may run next to nothing:
            // that is decided on the slow path.
            let subscriber_only = subscriptions.is_some() && resp_version & RESP_VERSION == 2;
            if authenticated_user.is_some()
                && !tx.active
                && !subscriber_only
                && !needs_slow_path(cmd[0])
            {
                #[cfg(feature = "lua")]
                if crate::commands::lua_command_runs_long_sync_vm(cmd.as_slice()) {
                    // Made once for the connection and kept: it is two dozen shared
                    // handles, each counted up to copy and down to drop, and a script
                    // needs none of them copied to run on this thread. Made again if
                    // the connection has become another user, or flagged
                    // itself `CLIENT NO-TOUCH`, since (#566).
                    let user_now = authenticated_user.as_deref().unwrap_or("default");
                    if lua_env.as_ref().is_some_and(|env| {
                        env.authenticated_user != user_now
                            || env.no_touch
                                != (resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0)
                    }) {
                        lua_env = None;
                    }
                    let env = &*lua_env.get_or_insert_with(|| {
                        crate::lua_vm_blocking::ClientExecEnv::snapshot(
                            &store,
                            &lastsave,
                            crate::lua_vm_blocking::AofBridge::Tokio(aof_tx.clone()),
                            &config,
                            &started_at,
                            &index_store,
                            &dict_store,
                            &wait_table,
                            &ts_index,
                            &pubsub,
                            &hub_tx,
                            &repl_state,
                            &watch_registry,
                            &client_registry,
                            &acl_store,
                            &acl_log,
                            &slowlog,
                            &latency,
                            &compaction_tx,
                            &cluster_state,
                            &monitor_registry,
                            &tracking_table,
                            &peer_addr,
                            client_id,
                            resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0,
                            authenticated_user.as_deref().unwrap_or("default"),
                        )
                    });
                    let (response, elapsed_us) = crate::lua_vm_blocking::run_lua_vm_blocking(
                        cmd.as_slice(),
                        &mut selected_db,
                        env,
                        crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed),
                        resp_version & RESP_VERSION,
                        &mut script_waits,
                    )
                    .await;
                    // Sent back to wait for the scripts running beside others: asleep,
                    // as an `EXEC` (`exec_waits_for_scripts`); dispatched again after.
                    #[cfg(feature = "lua")]
                    if crate::lua_vm_blocking::waits_for_scripts_beside(&response) {
                        let waits = script_waits
                            .take()
                            .expect("a script sent back holds what it waits with");
                        if std::mem::take(&mut aof_wait) {
                            crate::aof::written(&aof_tx).await;
                        }
                        let limit = HardLimit::new(
                            pubsub.limits(),
                            subscriptions.is_some(),
                            combined.len() + carried.len() - carried_from + unpresented,
                            client_id,
                        );
                        match Box::pin(script_waits_for(
                            waits,
                            &writer,
                            &mut combined,
                            subscriptions.as_ref(),
                            &mut Waiter {
                                reader: &mut reader,
                                carried: &mut carried,
                                carried_from,
                                held_elsewhere: lengths.len - (parse_offset + consumed),
                                kill_rx: &mut kill_rx,
                                client_registry: &client_registry,
                                client_id,
                                interrupted: &mut interrupted,
                                activity: &activity,
                                socket_fd,
                                repl_state: &repl_state,
                            },
                            limit,
                        ))
                        .await
                        {
                            Some(waits) => {
                                script_waits = Some(waits);
                                due |= crate::output_limits::REDISPATCH;
                                continue 'commands;
                            }
                            None => {
                                quit_requested = true;
                                break 'commands;
                            }
                        }
                    }
                    // A script that got past a `CLIENT PAUSE` before it was
                    // set, and did not run (`pause::HELD_IN_GATE`): read
                    // again, and held by the pause check.
                    if crate::pause::is_held(&response) {
                        due |= crate::output_limits::REDISPATCH;
                        continue;
                    }
                    if slowlog_enabled && elapsed_us >= slowlog.threshold_us() {
                        let client_name = client_registry
                            .get(client_id)
                            .map(|info| info.name.clone())
                            .unwrap_or_default();
                        slowlog.record(&cmd, elapsed_us, &peer_addr, client_name);
                    }
                    crate::output_limits::append_reply(
                        &mut combined,
                        &response,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }

                if !slowlog_enabled {
                    let mut response = commands::execute_command(Ctx {
                        cmd,
                        store: &store,
                        lastsave: &lastsave,
                        selected_db: &mut selected_db,
                        aof_tx: &aof_tx,
                        aof_enabled: crate::aof::AOF_ENABLED
                            .load(std::sync::atomic::Ordering::Relaxed),
                        config: &config,
                        started_at: &started_at,
                        index_store: &index_store,
                        dict_store: &dict_store,
                        wait_table: &wait_table,
                        ts_index: &ts_index,
                        pubsub: &pubsub,
                        hub_tx: &hub_tx,
                        repl_state: &repl_state,
                        watch_registry: watch_registry.as_ref(),
                        client_id,
                        client_registry: &client_registry,
                        resp: resp_version,
                        acl_store: &acl_store,
                        acl_log: &acl_log,
                        slowlog: &slowlog,
                        latency: &latency,
                        compaction_tx: &compaction_tx,
                        cluster: &cluster_state,
                        bypass_cluster_check: false,
                        apply_replication: false,
                        skip_write_side_effects: false,
                        peer_addr: &peer_addr,
                        peer_ipv6,
                        monitor_registry: &monitor_registry,
                        authenticated_user: authenticated_user.as_deref().unwrap_or("default"),
                        tracking_table: &tracking_table,
                        blocking: Some(blocking_slot.prime()),
                    });
                    if let Some(mut wait) = blocking_slot.take_parked() {
                        // Before its reply: what its client is told of what it did
                        // before it parked, or stopped to be run again.
                        crate::tracking::put_what_came_before(&mut combined);
                        if crate::aof::take_wait(&mut aof_wait, &mut aof_refused_from) {
                            crate::aof::written(&aof_tx).await;
                        }
                        if let Some(value) = wait.take_value() {
                            write_value_left!(value, response, consumed);
                        } else if let Some(left) = wait.take_beside() {
                            let aof =
                                crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed);
                            let at = (selected_db, aof, resp_version);
                            let env = || client_env!();
                            let done = crate::deferred::beside(left, env, at, response);
                            response = Box::pin(done).await;
                            // Sent back by a `CLIENT PAUSE` set meanwhile.
                            if crate::pause::is_held(&response) {
                                due |= crate::output_limits::REDISPATCH;
                                continue;
                            }
                        } else if let Some(offload) = wait.take_offload() {
                            let ran = std::mem::take(&mut response);
                            response =
                                Box::pin(crate::deferred::finish_on_tokio(offload, ran)).await;
                        } else {
                            let limit = HardLimit::new(
                                pubsub.limits(),
                                subscriptions.is_some(),
                                combined.len() + carried.len() - carried_from + unpresented,
                                client_id,
                            );
                            // Boxed, and so polled out of line: the wait is cold, and the
                            // connection's own future stays the size it is without it.
                            match Box::pin(park_blocking(
                                wait,
                                &mut blocking_slot,
                                &writer,
                                &mut combined,
                                subscriptions.as_ref(),
                                &mut Waiter {
                                    reader: &mut reader,
                                    carried: &mut carried,
                                    carried_from,
                                    held_elsewhere: lengths.len - (parse_offset + consumed),
                                    kill_rx: &mut kill_rx,
                                    client_registry: &client_registry,
                                    client_id,
                                    interrupted: &mut interrupted,
                                    activity: &activity,
                                    socket_fd,
                                    repl_state: &repl_state,
                                },
                                limit,
                            ))
                            .await
                            {
                                // `parse_offset` deliberately not advanced: the same
                                // command is re-dispatched, now carrying the delivery.
                                Ok(()) => {
                                    due |= crate::output_limits::REDISPATCH;
                                    continue;
                                }
                                Err(reply) => response = reply,
                            }
                        }
                    }

                    if interrupted.unblocked_with_error {
                        interrupted.unblocked_with_error = false;
                        response = crate::commands::blocking::UNBLOCKED.to_vec();
                    }
                    if interrupted.gone {
                        // It has left the line; there is nobody to reply to.
                        quit_requested = true;
                        break;
                    }
                    if std::mem::take(&mut interrupted.role_changed) {
                        // This node became a replica: told so, and closed.
                        combined.extend_from_slice(crate::commands::blocking::ROLE_CHANGED);
                        quit_requested = true;
                        break;
                    }
                    crate::output_limits::append_reply(
                        &mut combined,
                        &response,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }
                let mut waited_from: Option<(u64, u64)> = None;
                let mut response = commands::execute_command(Ctx {
                    cmd,
                    store: &store,
                    lastsave: &lastsave,
                    selected_db: &mut selected_db,
                    aof_tx: &aof_tx,
                    aof_enabled: crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed),
                    config: &config,
                    started_at: &started_at,
                    index_store: &index_store,
                    dict_store: &dict_store,
                    wait_table: &wait_table,
                    ts_index: &ts_index,
                    pubsub: &pubsub,
                    hub_tx: &hub_tx,
                    repl_state: &repl_state,
                    watch_registry: watch_registry.as_ref(),
                    client_id,
                    client_registry: &client_registry,
                    resp: resp_version,
                    acl_store: &acl_store,
                    acl_log: &acl_log,
                    slowlog: &slowlog,
                    latency: &latency,
                    compaction_tx: &compaction_tx,
                    cluster: &cluster_state,
                    bypass_cluster_check: false,
                    apply_replication: false,
                    skip_write_side_effects: false,
                    peer_addr: &peer_addr,
                    peer_ipv6,
                    monitor_registry: &monitor_registry,
                    authenticated_user: authenticated_user.as_deref().unwrap_or("default"),
                    tracking_table: &tracking_table,
                    blocking: Some(blocking_slot.prime()),
                });
                if let Some(mut wait) = blocking_slot.take_parked() {
                    // Before its reply: what its client is told of what it did
                    // before it parked, or stopped to be run again.
                    crate::tracking::put_what_came_before(&mut combined);
                    // What it took here, read before anything is awaited: another
                    // connection's command has its own time put there meanwhile.
                    let ran = if wait.runs_again() {
                        0
                    } else {
                        crate::cmdstats::last_command_us()
                    };
                    waited_from = Some((ran, now_us()));
                    if crate::aof::take_wait(&mut aof_wait, &mut aof_refused_from) {
                        crate::aof::written(&aof_tx).await;
                    }
                    if let Some(value) = wait.take_value() {
                        write_value_left!(value, response, consumed);
                        // The command's time, without its client's to read the reply.
                        waited_from = Some((ran, now_us()));
                    } else if let Some(left) = wait.take_beside() {
                        let aof =
                            crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed);
                        let at = (selected_db, aof, resp_version);
                        let env = || client_env!();
                        let done = crate::deferred::beside(left, env, at, response);
                        response = Box::pin(done).await;
                        // Sent back by a `CLIENT PAUSE` set meanwhile.
                        if crate::pause::is_held(&response) {
                            due |= crate::output_limits::REDISPATCH;
                            continue;
                        }
                    } else if let Some(offload) = wait.take_offload() {
                        let ran = std::mem::take(&mut response);
                        response = Box::pin(crate::deferred::finish_on_tokio(offload, ran)).await;
                    } else {
                        let limit = HardLimit::new(
                            pubsub.limits(),
                            subscriptions.is_some(),
                            combined.len() + carried.len() - carried_from + unpresented,
                            client_id,
                        );
                        // Boxed, and so polled out of line: the wait is cold, and the
                        // connection's own future stays the size it is without it.
                        match Box::pin(park_blocking(
                            wait,
                            &mut blocking_slot,
                            &writer,
                            &mut combined,
                            subscriptions.as_ref(),
                            &mut Waiter {
                                reader: &mut reader,
                                carried: &mut carried,
                                carried_from,
                                held_elsewhere: lengths.len - (parse_offset + consumed),
                                kill_rx: &mut kill_rx,
                                client_registry: &client_registry,
                                client_id,
                                interrupted: &mut interrupted,
                                activity: &activity,
                                socket_fd,
                                repl_state: &repl_state,
                            },
                            limit,
                        ))
                        .await
                        {
                            // See the note at the non-slowlog site above.
                            Ok(()) => {
                                due |= crate::output_limits::REDISPATCH;
                                continue;
                            }
                            Err(reply) => response = reply,
                        }
                    }
                }

                if interrupted.unblocked_with_error {
                    interrupted.unblocked_with_error = false;
                    response = crate::commands::blocking::UNBLOCKED.to_vec();
                }
                if interrupted.gone {
                    // It has left the line; there is nobody to reply to.
                    quit_requested = true;
                    break;
                }
                if std::mem::take(&mut interrupted.role_changed) {
                    // This node became a replica: told so, and closed.
                    combined.extend_from_slice(crate::commands::blocking::ROLE_CHANGED);
                    quit_requested = true;
                    break;
                }
                // What the handler measured, and for a command that waited
                // (`BLPOP`) the wait as well: the clock is not read again
                // around every command for this.
                let elapsed_us = match waited_from {
                    None => crate::cmdstats::last_command_us(),
                    Some((ran, from)) => ran + now_us().saturating_sub(from),
                };

                if elapsed_us >= slowlog.threshold_us() {
                    let client_name = client_registry
                        .get(client_id)
                        .map(|info| info.name.clone())
                        .unwrap_or_default();
                    // The command is still where it was read: it is read
                    // again for the log, now that it has turned out slow,
                    // where every command used to be copied in case it did.
                    if let Ok(Some((_, mut slow_cmd))) =
                        resp::parse::next_request(&mut buffer, parse_offset)
                    {
                        if let (Some(block), Some(value)) = (&argument, slow_cmd.get_mut(2))
                            && due & crate::output_limits::GIVEN != 0
                        {
                            *value = block;
                        }
                        slowlog.record(&slow_cmd, elapsed_us, &peer_addr, client_name);
                    }
                }
                crate::output_limits::append_reply(
                    &mut combined,
                    &response,
                    &mut due,
                    pubsub.limits(),
                );
                parse_offset += consumed;
                continue;
            }

            // ══════════════════════════════════════════════════════════════
            // SLOW PATH — auth, transactions, subscribe, psync
            // ══════════════════════════════════════════════════════════════
            let cmd_name = String::from_utf8_lossy(cmd[0]).to_ascii_uppercase();

            // ── Auth gate ─────────────────────────────────────────────────
            if authenticated_user.is_none()
                && !matches!(cmd_name.as_str(), "AUTH" | "QUIT" | "HELLO" | "RESET")
            {
                // As in Redis, nothing goes to the ACL log: no user was
                // refused anything.
                combined.extend_from_slice(b"-NOAUTH Authentication required.\r\n");
                parse_offset += consumed;
                continue;
            }

            // ── Permission check: the command, its keys, its channels ─────
            if let Some(ref username) = authenticated_user {
                let denied = acl_store
                    .read()
                    .get(username.as_str())
                    .and_then(|user| crate::acl::check_permission(user, &cmd_name, &cmd).err());
                if let Some(denied) = denied {
                    // As in Redis, a command there is no such command as, or
                    // with the wrong number of arguments, is refused for that
                    // before the user's rules are looked at.
                    let refusal = if !commands::server::is_command(&cmd_name) {
                        commands::handler::unknown_command(&cmd)
                    } else if let Some(wrong) = commands::arity::check(&cmd_name, &cmd) {
                        wrong
                    } else if tx.active && commands::transaction::not_allowed_in_multi(&cmd_name) {
                        crate::resp::write::resp_error(commands::transaction::NOT_IN_MULTI)
                    } else {
                        let _context = tx.active.then(|| crate::acl::log_context("multi"));
                        acl_log.record(
                            denied.reason(),
                            denied.object(),
                            username,
                            &crate::acl::log_client_info(&client_registry, client_id, &peer_addr),
                        );
                        format!("-{}\r\n", denied.message(username)).into_bytes()
                    };
                    // Refused inside MULTI, it is not queued, and EXEC runs nothing, as
                    // for a command refused for any other reason (#159). A refused
                    // EXEC discards the transaction, as in Redis.
                    let reply = commands::transaction::reject(
                        &mut tx,
                        &cmd,
                        watch_registry.as_ref(),
                        &dirty_flag,
                        commands::transaction::Monitored {
                            registry: &monitor_registry,
                            db: selected_db,
                            peer_addr: &peer_addr,
                        },
                        refusal,
                    );
                    if cmd_name == "EXEC" {
                        crate::cluster::routing::transaction_ended(
                            &cluster_state,
                            &client_registry,
                            client_id,
                        );
                    }
                    crate::output_limits::append_reply(
                        &mut combined,
                        &reply,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }
            }

            // ── Subscriptions ─────────────────────────────────────────────
            // A subscribed connection stays in this loop, with a task of its
            // own writing its messages. Under RESP3 that is all there is to
            // it; under RESP2 it may run nothing but the commands below while
            // it has subscriptions. Inside MULTI they are queued like any other
            // command, and EXEC runs them (#23).
            if crate::pubsub::is_subscription_command(cmd_name.as_str()) && !tx.active {
                if let Some(refusal) = crate::pubsub::shard_subscribe_refusal(
                    cmd_name.as_str(),
                    &cmd,
                    &cluster_state,
                    peer_ipv6,
                ) {
                    crate::output_limits::append_reply(
                        &mut combined,
                        &refusal,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }
                let subs = subscriptions.get_or_insert_with(|| {
                    open_subscriptions(&pubsub, &client_registry, client_id, &writer)
                });
                let reply = subs.handle(&cmd, resp_version & RESP_VERSION);
                crate::output_limits::append_reply(
                    &mut combined,
                    &reply,
                    &mut due,
                    pubsub.limits(),
                );
                if subs.total() == 0 {
                    subscriptions = None;
                }
                parse_offset += consumed;
                continue;
            }
            if resp_version & RESP_VERSION == 2
                && subscriptions.is_some()
                && let Some(reply) = crate::pubsub::resp2_subscriber_reply(cmd_name.as_str(), &cmd)
            {
                crate::output_limits::append_reply(
                    &mut combined,
                    &reply,
                    &mut due,
                    pubsub.limits(),
                );
                parse_offset += consumed;
                continue;
            }

            // ── Connection handoffs (break parse loop so `buffer` can be drained/moved) ──
            // A replica whose dataset may already be this master's is first
            // offered the fingerprint (see `replication::digest`), and the
            // connection stays a client until it asks again; so is one of a
            // master that lost its dataset (`ReplState::psync_offer`).
            // A replica does not take replicas of its own (#144).
            // Inside MULTI they are refused, as in Redis (`queue_refusal`), and
            // the transaction with them: they do not hand the connection over.
            if (cmd_name == "PSYNC" || cmd_name == "SYNC")
                && !tx.active
                && let Some(why) = repl_state.takes_no_replica(&cluster_state)
            {
                combined.extend_from_slice(&crate::resp::write::resp_error(why));
                parse_offset += consumed;
                continue;
            }
            if cmd_name == "PSYNC"
                && !tx.active
                && let Some(offer) = repl_state.psync_offer(
                    &cluster_state,
                    &client_registry,
                    client_id,
                    &cmd,
                    &store,
                )
            {
                crate::output_limits::append_reply(
                    &mut combined,
                    &offer,
                    &mut due,
                    pubsub.limits(),
                );
                parse_offset += consumed;
                continue;
            }
            if (cmd_name == "PSYNC" || cmd_name == "SYNC") && !tx.active {
                parse_offset += consumed;
                connection_handoff = Some(ConnectionHandoff::Replica {
                    legacy_sync: cmd_name == "SYNC",
                    psync: crate::replication::PsyncRequest::parse(&cmd),
                });
                break;
            }
            // Inside MULTI it is queued, as in Redis, and refused when EXEC
            // runs it (#550).
            if cmd_name == "MONITOR" && !tx.active {
                if monitoring.is_none() {
                    monitoring = Some(start_monitoring(
                        &monitor_registry,
                        &client_registry,
                        client_id,
                        &pubsub,
                        &writer,
                    ));
                    client_registry.update(client_id, |info| info.flags = "O".to_string());
                }
                combined.extend_from_slice(b"+OK\r\n");
                parse_offset += consumed;
                continue;
            }

            // A transaction's own commands with the wrong number of
            // arguments are refused before they do anything, as in Redis;
            // and, like any command refused inside MULTI, they take the
            // transaction with them. An EXEC refused so ends it (#550).
            if matches!(
                cmd_name.as_str(),
                "MULTI" | "EXEC" | "DISCARD" | "WATCH" | "UNWATCH" | "RESET"
            ) && let Some(wrong) = commands::arity::check(&cmd_name, &cmd)
            {
                let reply = commands::transaction::reject(
                    &mut tx,
                    &cmd,
                    watch_registry.as_ref(),
                    &dirty_flag,
                    commands::transaction::Monitored {
                        registry: &monitor_registry,
                        db: selected_db,
                        peer_addr: &peer_addr,
                    },
                    wrong,
                );
                if cmd_name == "EXEC" {
                    crate::cluster::routing::transaction_ended(
                        &cluster_state,
                        &client_registry,
                        client_id,
                    );
                }
                crate::output_limits::append_reply(
                    &mut combined,
                    &reply,
                    &mut due,
                    pubsub.limits(),
                );
                parse_offset += consumed;
                continue;
            }

            // `MULTI` or `EXEC`, as the client wrote it: for MONITOR, below.
            let transaction_word: Option<Vec<u8>> =
                matches!(cmd_name.as_str(), "MULTI" | "EXEC").then(|| cmd[0].to_vec());

            // ── Transaction + Auth commands ───────────────────────────────
            // Queued, inside MULTI: counted when EXEC runs them.
            let queued_here =
                tx.active && matches!(cmd_name.as_str(), "UNWATCH" | "AUTH" | "WAIT" | "WAITAOF");
            // For `INFO commandstats`: the time of the command, less the
            // time a `WAIT` or `WAITAOF` spent blocked (`waited_for`), as
            // Redis counts the work of the call and not the wait of a
            // blocked client.
            let started = Instant::now();
            let mut waited_for = std::time::Duration::ZERO;
            let mut response = match cmd_name.as_str() {
                "MULTI" => {
                    if tx.active {
                        b"-ERR MULTI calls can not be nested\r\n".to_vec()
                    } else {
                        tx.active = true;
                        b"+OK\r\n".to_vec()
                    }
                }

                "DISCARD" => {
                    if !tx.active {
                        b"-ERR DISCARD without MULTI\r\n".to_vec()
                    } else {
                        watch_registry.as_ref().unwatch_all(
                            &tx.watched_keys
                                .iter()
                                .map(|_| Arc::clone(&dirty_flag))
                                .collect::<Vec<_>>(),
                        );
                        tx.reset();
                        dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                        b"+OK\r\n".to_vec()
                    }
                }

                "WATCH" => {
                    if tx.active {
                        b"-ERR WATCH inside MULTI is not allowed\r\n".to_vec()
                    } else if cmd.len() < 2 {
                        b"-ERR wrong number of arguments for 'watch' command\r\n".to_vec()
                    } else {
                        for key in &cmd[1..] {
                            // A key that has already expired is deleted, on
                            // a master, and watched as the absent key it is.
                            // A replica keeps it until its master's `DEL`
                            // comes: it is watched as expired (Redis's
                            // `watchedKey.expired`), and that `DEL` is no
                            // change (#666).
                            let expired =
                                commands::helpers::lazy_expire_key(&store, selected_db, key)
                                    && crate::watch::presence(&store, selected_db, key)
                                        == crate::watch::Presence::Expired;
                            tx.watch_key(selected_db, key, expired);
                            watch_registry.as_ref().watch(
                                selected_db,
                                key,
                                Arc::clone(&dirty_flag),
                                expired,
                            );
                        }
                        b"+OK\r\n".to_vec()
                    }
                }

                // Inside MULTI it is queued, as in Redis: run there, it
                // dropped the watches, and EXEC ran after a watched key
                // had changed (#550).
                "UNWATCH" if !tx.active => {
                    watch_registry.as_ref().unwatch_all(
                        &tx.watched_keys
                            .iter()
                            .map(|_| Arc::clone(&dirty_flag))
                            .collect::<Vec<_>>(),
                    );
                    tx.unwatch_keys();
                    dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                    b"+OK\r\n".to_vec()
                }

                // RESET: the connection as it was when it was opened. The
                // transaction and the watches are dropped, subscriptions and
                // tracking ended, the database is 0, the protocol RESP2, the
                // name gone — and the user is `default` again, if `default`
                // needs no password, or nobody.
                "RESET" => {
                    watch_registry.as_ref().unwatch_all(
                        &tx.watched_keys
                            .iter()
                            .map(|_| Arc::clone(&dirty_flag))
                            .collect::<Vec<_>>(),
                    );
                    tx.reset();
                    dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                    selected_db = 0;
                    resp_version = 2;
                    subscriptions = None;
                    if client_registry
                        .get(client_id)
                        .map(|i| i.tracking)
                        .unwrap_or(false)
                    {
                        tracking_table.disable_tracking();
                    }
                    tracking_table.unregister_client(client_id);
                    monitoring = None;
                    // `HIMPORT` fieldsets are the connection's state (#566).
                    crate::commands::hash_import::forget_client(client_id);
                    client_registry.update(client_id, |info| {
                        info.no_evict = false;
                        info.no_touch = false;
                        info.resp = 2;
                        info.name = String::new();
                        info.tracking = false;
                        info.tracking_bcast = false;
                        info.tracking_optin = false;
                        info.tracking_optout = false;
                        info.tracking_noloop = false;
                        info.tracking_caching_next = None;
                        info.tracking_prefixes.clear();
                        info.tracking_redirect = None;
                        info.tracking_redirect_broken = false;
                        info.asking = false;
                        info.flags = "N".to_string();
                        info.user = "default".to_string();
                    });
                    authenticated_user = if crate::acl::default_user_is_open(&acl_store) {
                        if let Some(user) = acl_store.read().get("default") {
                            crate::acl::track_restriction_counters(
                                user,
                                &mut restricted.key,
                                &mut restricted.cmd,
                            );
                        }
                        Some("default".to_string())
                    } else {
                        crate::acl::clear_restriction_counters(
                            &mut restricted.key,
                            &mut restricted.cmd,
                        );
                        None
                    };
                    b"+RESET\r\n".to_vec()
                }

                "EXEC" => {
                    // What it held while it waited for scripts, if it did:
                    // held until it has run, or let go of if it does not.
                    #[cfg(feature = "lua")]
                    let waited = exec_waits.take();
                    // Whether it waited for its values on disk already: not
                    // twice. One that waited for scripts did so before.
                    let mut read_back = exec_read.take();
                    #[cfg(feature = "lua")]
                    let waited_before = waited.is_some();
                    #[cfg(not(feature = "lua"))]
                    let waited_before = false;
                    // One watching transaction at a time, from its check to
                    // its last command. See `WATCHED_EXEC`.
                    let _one_at_a_time = if tx.active && !tx.watched_keys.is_empty() {
                        Some(commands::transaction::WATCHED_EXEC.lock().await)
                    } else {
                        None
                    };
                    // A watched key whose time ran out while it was watched
                    // has been modified, whether or not anything has got
                    // round to removing it. Removing it now says so.
                    for (db, key) in &tx.watched_keys {
                        commands::helpers::lazy_expire_key(&store, *db, key);
                    }
                    // When it was routed, for the check inside its gates.
                    let mut routed = crate::cluster::routing::Routed::default();
                    let refusal = if !tx.active {
                        None
                    } else if let Some(busy) =
                        commands::transaction::exec_refusal(&cmd, &tx.queue, &repl_state)
                    {
                        // Before anything else, as for any command: a
                        // script has the server.
                        Some(busy)
                    } else if tx.aborted {
                        Some(
                            b"-EXECABORT Transaction discarded because of previous errors.\r\n"
                                .to_vec(),
                        )
                    } else {
                        crate::cluster::routing::exec_refusal(
                            &crate::cluster::routing::Caller {
                                cluster: &cluster_state,
                                registry: &client_registry,
                                client_id,
                                store: &store,
                                db: selected_db,
                                ipv6: peer_ipv6,
                            },
                            &tx.queue,
                            &mut routed,
                        )
                        // A value it needs could not be read: none of it runs.
                        .or_else(|| match &read_back {
                            Some(Err(e)) => Some(commands::handler::disk_error(e)),
                            _ => None,
                        })
                    };
                    if !tx.active {
                        b"-ERR EXEC without MULTI\r\n".to_vec()
                    } else if let Some(refusal) = refusal {
                        // Nothing runs: the transaction is discarded whole.
                        watch_registry.as_ref().unwatch_all(
                            &tx.watched_keys
                                .iter()
                                .map(|_| Arc::clone(&dirty_flag))
                                .collect::<Vec<_>>(),
                        );
                        tx.reset();
                        dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                        refusal
                    } else if !waited_before
                        // One whose watch has failed runs nothing.
                        && !dirty_flag.load(std::sync::atomic::Ordering::Acquire)
                        && crate::store::promote::on()
                        && let Some(reads) = commands::transaction::first(
                            &store,
                            selected_db,
                            &tx.queue,
                            &mut read_back,
                            &activity,
                            &repl_state,
                        )
                    {
                        // Its values on disk are read back, or room comes at
                        // `maxmemory` as others go there, while it holds
                        // nothing, its connection asleep, and it is dispatched
                        // again, whole: as one that waits for scripts, below.
                        drop(_one_at_a_time);
                        if std::mem::take(&mut aof_wait) {
                            crate::aof::written(&aof_tx).await;
                        }
                        let limit = HardLimit::new(
                            pubsub.limits(),
                            subscriptions.is_some(),
                            combined.len() + carried.len() - carried_from + unpresented,
                            client_id,
                        );
                        match Box::pin(asleep_until(
                            reads.done(),
                            true,
                            &writer,
                            &mut combined,
                            subscriptions.as_ref(),
                            &mut Waiter {
                                reader: &mut reader,
                                carried: &mut carried,
                                carried_from,
                                held_elsewhere: lengths.len - (parse_offset + consumed),
                                kill_rx: &mut kill_rx,
                                client_registry: &client_registry,
                                client_id,
                                interrupted: &mut interrupted,
                                activity: &activity,
                                socket_fd,
                                repl_state: &repl_state,
                            },
                            limit,
                        ))
                        .await
                        {
                            Some(done) => {
                                exec_read = Some(done);
                                due |= crate::output_limits::REDISPATCH;
                                continue 'commands;
                            }
                            None => {
                                quit_requested = true;
                                break 'commands;
                            }
                        }
                    } else {
                        // From the check of the watched keys to the last queued
                        // command, the transaction is alone: no other command —
                        // read or write — runs in between. See `command_gate`.
                        // A queued WAIT counts the replicas that have what was
                        // written before this EXEC: each one's target taken after
                        // a hub barrier, as WAIT takes it outside a transaction.
                        // Taken here, before the gates: nothing waits inside them.
                        let wait_targets = if commands::transaction::queues_wait(&tx.queue)
                            && repl_state
                                .connected_replicas
                                .load(std::sync::atomic::Ordering::Relaxed)
                                > 0
                        {
                            let (barrier_tx, barrier_rx) = tokio::sync::oneshot::channel();
                            if hub_tx
                                .send(crate::replication::HubMsg::Barrier(barrier_tx))
                                .is_ok()
                            {
                                let _ = barrier_rx.await;
                            }
                            Some(repl_state.wait_targets())
                        } else {
                            None
                        };
                        // The test hook that holds a write up before its gates
                        // (`pause::test_stall_before_the_gate`).
                        #[cfg(debug_assertions)]
                        for queued in &tx.queue {
                            let queued: Vec<&[u8]> = queued.iter().map(Vec::as_slice).collect();
                            crate::pause::test_stall_before_the_gate(&queued);
                        }
                        #[cfg(not(feature = "lua"))]
                        let _alone = crate::command_gate::enter_alone();
                        // A script running beside others holds the gate for
                        // as long as it runs. Waited for here, the slots of
                        // the gate taken already would hold every thread
                        // they belong to: the connection waits for it
                        // asleep instead, and the `EXEC` is dispatched
                        // again, whole (#882).
                        //
                        // A labelled block, so that nothing holding a gate's
                        // guard is in scope across the wait: the connection's
                        // future is sent between threads.
                        #[cfg(feature = "lua")]
                        let (_alone, _waited) = 'gate: {
                            let waits = match crate::tag_locks::exec_alone(waited) {
                                Ok(taken) => break 'gate taken,
                                Err(waits) => waits,
                            };
                            {
                                // Not held while it waits: another
                                // connection's replies before its own watching
                                // `EXEC` would wait with it. The dispatch
                                // again takes it again; the watches are
                                // checked inside the gates.
                                drop(_one_at_a_time);
                                if std::mem::take(&mut aof_wait) {
                                    crate::aof::written(&aof_tx).await;
                                }
                                let limit = HardLimit::new(
                                    pubsub.limits(),
                                    subscriptions.is_some(),
                                    combined.len() + carried.len() - carried_from + unpresented,
                                    client_id,
                                );
                                match Box::pin(exec_waits_for_scripts(
                                    waits,
                                    &writer,
                                    &mut combined,
                                    subscriptions.as_ref(),
                                    &mut Waiter {
                                        reader: &mut reader,
                                        carried: &mut carried,
                                        carried_from,
                                        held_elsewhere: lengths.len - (parse_offset + consumed),
                                        kill_rx: &mut kill_rx,
                                        client_registry: &client_registry,
                                        client_id,
                                        interrupted: &mut interrupted,
                                        activity: &activity,
                                        socket_fd,
                                        repl_state: &repl_state,
                                    },
                                    limit,
                                ))
                                .await
                                {
                                    Some(waits) => {
                                        exec_waits = Some(waits);
                                        // Held on, over this wait too.
                                        exec_read = read_back;
                                        due |= crate::output_limits::REDISPATCH;
                                        continue 'commands;
                                    }
                                    None => {
                                        // Gone: nothing runs, and nobody
                                        // is there to answer.
                                        quit_requested = true;
                                        break 'commands;
                                    }
                                }
                            }
                        };
                        // And as one write: a snapshot, a backup or a full sync cuts
                        // before it or after it, never between two of its commands
                        // (#148). The writes it runs are inside this one.
                        let _whole = crate::write_gate::enter();
                        // A `CLIENT PAUSE` set since it passed the pause
                        // check: out of the gates, read again, and held by
                        // that check, the transaction as it was (#629). See
                        // `pause::pause_clients`.
                        if crate::pause::writes_must_check(routed.at())
                            && crate::pause::exec_held_in_gate(&tx.queue)
                        {
                            due |= crate::output_limits::REDISPATCH;
                            continue;
                        }
                        // One time for the whole transaction, as Redis's
                        // `commandTimeSnapshot` (#659): a key or hash field
                        // whose deadline falls while it runs is there for
                        // every command in it, or gone for every one. Taken
                        // alone, so nothing else runs between this moment and
                        // its last command, and no sweep removes a key from
                        // under it (the sweeps take the command gate).
                        let _clock = crate::script_clock::freeze();
                        // A watched key whose time has run out by then has
                        // been modified (Redis's `isWatchedKeyExpired`, by
                        // the same time): checked here as well as above, for
                        // a deadline that fell while this waited for its
                        // gates, and for a replica, where nothing removes it.
                        if commands::transaction::watched_key_expired(
                            &store,
                            &tx,
                            watch_registry.as_ref(),
                            &dirty_flag,
                        ) {
                            dirty_flag.store(true, std::sync::atomic::Ordering::Release);
                        }
                        // A `MIGRATE` is moving one of its keys, or its keys
                        // have left since it was routed (#331): it is given up
                        // whole (`routing::exec_refusal_in_gate`), before it
                        // makes room, as a command routes before it makes room.
                        let in_gate = crate::cluster::routing::exec_refusal_in_gate(
                            &crate::cluster::routing::Caller {
                                cluster: &cluster_state,
                                registry: &client_registry,
                                client_id,
                                store: &store,
                                db: selected_db,
                                ipv6: peer_ipv6,
                            },
                            &tx.queue,
                            routed,
                        );
                        // Room made now, if memory is over the limit, before
                        // any of its commands and before its writes are
                        // grouped, as Redis makes it before the `EXEC`; none
                        // while they run (`eviction::ExecRoom`). A key evicted
                        // that it watches has been modified. If none could be
                        // made and a command queued may add to memory, it is
                        // refused whole.
                        let exec_room = if in_gate.is_some() {
                            Ok(None)
                        } else {
                            crate::eviction::exec_starts(&tx.queue, || {
                                commands::handler::make_room_for_exec(&mut Ctx {
                                    cmd: Vec::new(),
                                    store: &store,
                                    lastsave: &lastsave,
                                    selected_db: &mut selected_db,
                                    aof_tx: &aof_tx,
                                    aof_enabled: crate::aof::AOF_ENABLED
                                        .load(std::sync::atomic::Ordering::Relaxed),
                                    config: &config,
                                    started_at: &started_at,
                                    index_store: &index_store,
                                    dict_store: &dict_store,
                                    wait_table: &wait_table,
                                    ts_index: &ts_index,
                                    pubsub: &pubsub,
                                    hub_tx: &hub_tx,
                                    repl_state: &repl_state,
                                    watch_registry: watch_registry.as_ref(),
                                    client_id,
                                    client_registry: &client_registry,
                                    resp: resp_version,
                                    acl_store: &acl_store,
                                    acl_log: &acl_log,
                                    slowlog: &slowlog,
                                    latency: &latency,
                                    compaction_tx: &compaction_tx,
                                    cluster: &cluster_state,
                                    bypass_cluster_check: false,
                                    apply_replication: false,
                                    skip_write_side_effects: false,
                                    peer_addr: &peer_addr,
                                    peer_ipv6,
                                    monitor_registry: &monitor_registry,
                                    authenticated_user: authenticated_user
                                        .as_deref()
                                        .unwrap_or("default"),
                                    tracking_table: &tracking_table,
                                    blocking: None,
                                })
                            })
                            .map(Some)
                        };
                        let (_exec_room, no_room) = match exec_room {
                            Ok(room) => (room, None),
                            Err(refusal) => (None, Some(refusal)),
                        };
                        // And to replicas and the AOF as one: its writes in the
                        // stream between a `MULTI` and an `EXEC`, its records
                        // written together (#172). Dropped first, while the
                        // gates are still held.
                        let _propagation = crate::replication::PropagationGroup::begin(
                            &repl_state,
                            &hub_tx,
                            &aof_tx,
                        );
                        let refused = in_gate.or(no_room);
                        if refused.is_some()
                            || dirty_flag.load(std::sync::atomic::Ordering::Acquire)
                        {
                            watch_registry.as_ref().unwatch_all(
                                &tx.watched_keys
                                    .iter()
                                    .map(|_| Arc::clone(&dirty_flag))
                                    .collect::<Vec<_>>(),
                            );
                            tx.reset();
                            dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                            // RESP3 has a dedicated null type (`_`); a RESP2-style `*-1` null
                            // array is not guaranteed to be recognized as null by a strict RESP3
                            // parser (redis-py's, e.g., parses it as an empty array instead),
                            // which breaks WATCH-abort detection for RESP3 clients entirely.
                            if let Some(refusal) = refused {
                                refusal
                            } else if resp_version & RESP_VERSION == 3 {
                                crate::resp::write::resp_null_resp3()
                            } else {
                                crate::resp::write::resp_null_array()
                            }
                        } else if let Some(sets) =
                            exec_fast_apply_sets(tx.watched_keys.is_empty(), &tx.queue)
                                // The fast path writes without going through the
                                // per-command ACL check. A user with any
                                // restriction takes the generic path, where each
                                // queued command is checked against the rules in
                                // force now — not the ones in force when it was
                                // queued.
                                .filter(|_| !restricted.key && !restricted.cmd)
                        {
                            // ── Lock-held fast-apply path ────────────────────────────────────
                            // The generic path checks `dirty_flag` unlocked, then dispatches the
                            // queued write through the normal per-command path, which re-acquires
                            // the shard lock internally — there's a real gap between "checked
                            // clean" and "committed" during which another connection's write (on
                            // a different worker thread) can land, get lost by neither side ever
                            // observing the other. That's the lost-update race this closes for the
                            // common single/simple-multi-key CAS shape: acquire every affected
                            // shard's write lock up front (sorted by address so two concurrent
                            // fast-apply EXECs can't deadlock on each other), verify `dirty_flag`
                            // *while holding them*, and only then mutate — so no other writer to
                            // any of these shards can possibly interleave between the check and
                            // the commit. We can't just hold the lock and call the normal
                            // per-command dispatch path here: it would try to re-acquire the same
                            // (non-reentrant) shard lock and deadlock against itself. So this path
                            // applies the mutation directly, then replays the exact same
                            // replication/AOF/watch-notify/monitor/tracking side effects via
                            // `apply_write_side_effects` (shared with the normal path, not a
                            // hand-duplicated copy) so nothing observable differs except the race
                            // being closed.
                            let mut shard_ptrs: Vec<usize> = Vec::new();
                            let mut shards: Vec<&store::Shard> = Vec::new();
                            for (db_idx, key) in tx.watched_keys.iter() {
                                let shard = store::get_shard(&store[*db_idx], key);
                                let ptr = Arc::as_ptr(shard) as usize;
                                if !shard_ptrs.contains(&ptr) {
                                    shard_ptrs.push(ptr);
                                    shards.push(shard);
                                }
                            }
                            for (key, _) in sets.iter() {
                                let shard = store::get_shard(&store[selected_db], key);
                                let ptr = Arc::as_ptr(shard) as usize;
                                if !shard_ptrs.contains(&ptr) {
                                    shard_ptrs.push(ptr);
                                    shards.push(shard);
                                }
                            }
                            let mut order: Vec<usize> = (0..shards.len()).collect();
                            order.sort_by_key(|&i| shard_ptrs[i]);

                            // Hold the write gate across the mutation and its side effects,
                            // like any other write (see `write_gate`). Taken before the
                            // shard locks: gate first, shards second, everywhere.
                            let _write_gate = crate::write_gate::enter();
                            // …and, ahead of the shard locks too, the order of
                            // these keys' writes in the stream (`write_order`).
                            let _write_order = crate::write_order::lock_keys(
                                selected_db,
                                sets.iter().map(|(key, _)| key.as_bytes()),
                            );
                            let mut guards: Vec<(usize, _)> = order
                                .iter()
                                .map(|&i| (shard_ptrs[i], shards[i].write()))
                                .collect();

                            // A handoff that set its pause before the gates were
                            // taken has refused this transaction already
                            // (`routing::exec_refusal_in_gate`); one set since waits
                            // for the write gate before it takes its cut.
                            if dirty_flag.load(Ordering::Acquire) {
                                drop(guards);
                                watch_registry.as_ref().unwatch_all(
                                    &tx.watched_keys
                                        .iter()
                                        .map(|_| Arc::clone(&dirty_flag))
                                        .collect::<Vec<_>>(),
                                );
                                tx.reset();
                                dirty_flag.store(false, Ordering::Release);
                                if resp_version & RESP_VERSION == 3 {
                                    crate::resp::write::resp_null_resp3()
                                } else {
                                    crate::resp::write::resp_null_array()
                                }
                            } else {
                                // Each SET is a use, and a modification, of its
                                // key, as the same SET is outside a transaction
                                // (it went unrecorded here) — a `NO-TOUCH`
                                // client's too: writes count as uses (#566).
                                let _access = crate::eviction::recording().then(|| {
                                    crate::store::AccessScope::open(crate::eviction::write_stamp(
                                        std::time::Instant::now(),
                                    ))
                                });
                                for (key, value) in sets.iter() {
                                    let shard = store::get_shard(&store[selected_db], key);
                                    let ptr = Arc::as_ptr(shard) as usize;
                                    if let Some((_, guard)) =
                                        guards.iter_mut().find(|(p, _)| *p == ptr)
                                    {
                                        drop(guard.set_str_expiring(key, value, None));
                                    }
                                    // Notify while STILL HOLDING this key's shard lock. Doing this
                                    // after `drop(guards)` below would reopen the exact race this
                                    // path exists to close: another fast-apply EXEC could acquire
                                    // the now-free lock and check `dirty_flag` before this notify
                                    // sets it, observe clean, and overwrite this write.
                                    // notify_written() only touches the (separate) watch-registry
                                    // lock, never the store, so calling it here cannot deadlock
                                    // against the shard lock we're holding.
                                    watch_registry
                                        .as_ref()
                                        .notify_written(selected_db, key.as_bytes());
                                }
                                // A plain SET takes the key's time to live away, in
                                // the same step as it writes the value. Every
                                // shard is let go of before what a SET wrote over
                                // is announced (`store::unlock_together`).
                                store::unlock_together(guards.into_iter().map(|(_, guard)| guard));

                                let count = sets.len();
                                let mut exec_out = format!("*{count}\r\n").into_bytes();
                                for (key, value) in sets.iter() {
                                    let raw_cmd =
                                        [b"SET".to_vec(), key.clone().into_bytes(), value.clone()];
                                    let cmd_ctx = Ctx {
                                        cmd: raw_cmd.iter().map(|v| v.as_slice()).collect(),
                                        store: &store,
                                        lastsave: &lastsave,
                                        selected_db: &mut selected_db,
                                        aof_tx: &aof_tx,
                                        aof_enabled: crate::aof::AOF_ENABLED
                                            .load(std::sync::atomic::Ordering::Relaxed),
                                        config: &config,
                                        started_at: &started_at,
                                        index_store: &index_store,
                                        dict_store: &dict_store,
                                        wait_table: &wait_table,
                                        ts_index: &ts_index,
                                        pubsub: &pubsub,
                                        hub_tx: &hub_tx,
                                        repl_state: &repl_state,
                                        watch_registry: watch_registry.as_ref(),
                                        client_id,
                                        client_registry: &client_registry,
                                        resp: resp_version,
                                        acl_store: &acl_store,
                                        acl_log: &acl_log,
                                        slowlog: &slowlog,
                                        latency: &latency,
                                        compaction_tx: &compaction_tx,
                                        cluster: &cluster_state,
                                        bypass_cluster_check: false,
                                        apply_replication: false,
                                        skip_write_side_effects: false,
                                        peer_addr: &peer_addr,
                                        peer_ipv6,
                                        monitor_registry: &monitor_registry,
                                        authenticated_user: authenticated_user
                                            .as_deref()
                                            .unwrap_or("default"),
                                        tracking_table: &tracking_table,
                                        blocking: None,
                                    };
                                    crate::keyspace_events::notify(
                                        cmd_ctx.pubsub,
                                        *cmd_ctx.selected_db,
                                        crate::keyspace_events::KS_STRING,
                                        "set",
                                        key,
                                    );
                                    commands::handler::apply_write_side_effects(
                                        &cmd_ctx, "SET", b"+OK\r\n",
                                    );
                                    exec_out.extend_from_slice(b"+OK\r\n");
                                }

                                watch_registry.as_ref().unwatch_all(
                                    &tx.watched_keys
                                        .iter()
                                        .map(|_| Arc::clone(&dirty_flag))
                                        .collect::<Vec<_>>(),
                                );
                                tx.reset();
                                dirty_flag.store(false, Ordering::Release);
                                exec_out
                            }
                        } else {
                            let queued = std::mem::take(&mut tx.queue);
                            let count = queued.len();
                            let mut exec_out = format!("*{count}\r\n").into_bytes();

                            // A plain FLUSHALL here is not counted as lazily freed.
                            let _queued = crate::lazyfree::running_queued();
                            // What the queued commands write to the ACL log is
                            // in context `multi`, as in Redis.
                            let _context = crate::acl::log_context("multi");
                            for queued_cmd in queued {
                                tx.replies.runs(
                                    &queued_cmd[0],
                                    exec_out.len(),
                                    reply_gate.drops_reply(),
                                );
                                let queued_name = queued_cmd
                                    .first()
                                    .map(|name| String::from_utf8_lossy(name).to_ascii_uppercase())
                                    .unwrap_or_default();
                                // SUBSCRIBE and its kind, queued: run as they run
                                // outside a transaction, their reply this command's
                                // place in EXEC's, as in Redis (#23).
                                if crate::pubsub::is_subscription_command(&queued_name) {
                                    let args: Vec<&[u8]> =
                                        queued_cmd.iter().map(|b| b.as_slice()).collect();
                                    let subs = subscriptions.get_or_insert_with(|| {
                                        open_subscriptions(
                                            &pubsub,
                                            &client_registry,
                                            client_id,
                                            &writer,
                                        )
                                    });
                                    exec_out.extend_from_slice(
                                        &subs.handle(&args, resp_version & RESP_VERSION),
                                    );
                                    if subs.total() == 0 {
                                        subscriptions = None;
                                    }
                                    continue;
                                }
                                // Those the connection loop answers itself outside a
                                // transaction, answered as Redis's EXEC answers them
                                // (#550, #499).
                                if matches!(
                                    queued_name.as_str(),
                                    "AUTH" | "HELLO" | "UNWATCH" | "MONITOR" | "WAIT" | "WAITAOF"
                                ) {
                                    let args: Vec<&[u8]> =
                                        queued_cmd.iter().map(|b| b.as_slice()).collect();
                                    let reply = if queued_name == "AUTH" {
                                        commands::login::Login {
                                            acl_store: &acl_store,
                                            acl_log: &acl_log,
                                            client_registry: &client_registry,
                                            client_id,
                                            peer_addr: &peer_addr,
                                            user: &mut authenticated_user,
                                            key_restricted: &mut restricted.key,
                                            cmd_restricted: &mut restricted.cmd,
                                        }
                                        .auth(&args)
                                    } else if queued_name == "HELLO" {
                                        commands::login::Login {
                                            acl_store: &acl_store,
                                            acl_log: &acl_log,
                                            client_registry: &client_registry,
                                            client_id,
                                            peer_addr: &peer_addr,
                                            user: &mut authenticated_user,
                                            key_restricted: &mut restricted.key,
                                            cmd_restricted: &mut restricted.cmd,
                                        }
                                        .hello(
                                            &args,
                                            &mut resp_version,
                                            &repl_state,
                                            cluster_state.enabled,
                                        )
                                    } else {
                                        commands::transaction::connection_reply_in_exec(
                                            &queued_name,
                                            &args,
                                            &commands::transaction::InExec {
                                                acl_store: &acl_store,
                                                acl_log: &acl_log,
                                                user: authenticated_user
                                                    .as_deref()
                                                    .unwrap_or("default"),
                                                peer_addr: &peer_addr,
                                                client_registry: &client_registry,
                                                client_id,
                                                repl_state: &repl_state,
                                                wait_targets: wait_targets.as_deref(),
                                            },
                                        )
                                        .unwrap_or_default()
                                    };
                                    crate::cmdstats::record(
                                        &queued_name,
                                        &args,
                                        &reply,
                                        std::time::Duration::ZERO,
                                    );
                                    exec_out.extend_from_slice(&reply);
                                    continue;
                                }
                                let raw_cmd = queued_cmd.clone();
                                #[cfg(feature = "lua")]
                                let exec_slices: Vec<&[u8]> =
                                    queued_cmd.iter().map(|b| b.as_slice()).collect();

                                #[cfg(feature = "lua")]
                                let (resp, elapsed_us) = {
                                    let cmd_start = std::time::Instant::now();
                                    let r = commands::execute_command(Ctx {
                                        cmd: exec_slices,
                                        store: &store,
                                        lastsave: &lastsave,
                                        selected_db: &mut selected_db,
                                        aof_tx: &aof_tx,
                                        aof_enabled: crate::aof::AOF_ENABLED
                                            .load(std::sync::atomic::Ordering::Relaxed),
                                        config: &config,
                                        started_at: &started_at,
                                        index_store: &index_store,
                                        dict_store: &dict_store,
                                        wait_table: &wait_table,
                                        ts_index: &ts_index,
                                        pubsub: &pubsub,
                                        hub_tx: &hub_tx,
                                        repl_state: &repl_state,
                                        watch_registry: watch_registry.as_ref(),
                                        client_id,
                                        client_registry: &client_registry,
                                        resp: resp_version,
                                        acl_store: &acl_store,
                                        acl_log: &acl_log,
                                        slowlog: &slowlog,
                                        latency: &latency,
                                        compaction_tx: &compaction_tx,
                                        cluster: &cluster_state,
                                        bypass_cluster_check: false,
                                        apply_replication: false,
                                        skip_write_side_effects: false,
                                        peer_addr: &peer_addr,
                                        peer_ipv6,
                                        monitor_registry: &monitor_registry,
                                        authenticated_user: authenticated_user
                                            .as_deref()
                                            .unwrap_or("default"),
                                        tracking_table: &tracking_table,
                                        blocking: None,
                                    });
                                    (r, cmd_start.elapsed().as_micros() as u64)
                                };

                                #[cfg(not(feature = "lua"))]
                                let (resp, elapsed_us) = {
                                    let cmd_start = std::time::Instant::now();
                                    let r = commands::execute_command(Ctx {
                                        cmd: queued_cmd.iter().map(|b| b.as_slice()).collect(),
                                        store: &store,
                                        lastsave: &lastsave,
                                        selected_db: &mut selected_db,
                                        aof_tx: &aof_tx,
                                        aof_enabled: crate::aof::AOF_ENABLED
                                            .load(std::sync::atomic::Ordering::Relaxed),
                                        config: &config,
                                        started_at: &started_at,
                                        index_store: &index_store,
                                        dict_store: &dict_store,
                                        wait_table: &wait_table,
                                        ts_index: &ts_index,
                                        pubsub: &pubsub,
                                        hub_tx: &hub_tx,
                                        repl_state: &repl_state,
                                        watch_registry: watch_registry.as_ref(),
                                        client_id,
                                        client_registry: &client_registry,
                                        resp: resp_version,
                                        acl_store: &acl_store,
                                        acl_log: &acl_log,
                                        slowlog: &slowlog,
                                        latency: &latency,
                                        compaction_tx: &compaction_tx,
                                        cluster: &cluster_state,
                                        bypass_cluster_check: false,
                                        apply_replication: false,
                                        skip_write_side_effects: false,
                                        peer_addr: &peer_addr,
                                        peer_ipv6,
                                        monitor_registry: &monitor_registry,
                                        authenticated_user: authenticated_user
                                            .as_deref()
                                            .unwrap_or("default"),
                                        tracking_table: &tracking_table,
                                        blocking: None,
                                    });
                                    (r, cmd_start.elapsed().as_micros() as u64)
                                };

                                if elapsed_us >= slowlog.threshold_us() {
                                    slowlog.record(
                                        &raw_cmd,
                                        elapsed_us,
                                        &peer_addr,
                                        // The name now: a queued CLIENT SETNAME
                                        // or HELLO may have changed it.
                                        client_registry
                                            .get(client_id)
                                            .map(|info| info.name.clone())
                                            .unwrap_or_default(),
                                    );
                                }

                                exec_out.extend_from_slice(&resp);
                                // A queued `CLIENT NO-TOUCH` takes hold with
                                // the command after it (#566).
                                if queued_name == "CLIENT" {
                                    resp_version = with_no_touch(
                                        resp_version,
                                        client_registry.get_no_touch(client_id),
                                    );
                                }
                            }

                            watch_registry.as_ref().unwatch_all(
                                &tx.watched_keys
                                    .iter()
                                    .map(|_| Arc::clone(&dirty_flag))
                                    .collect::<Vec<_>>(),
                            );
                            tx.reset();
                            dirty_flag.store(false, std::sync::atomic::Ordering::Release);
                            exec_out
                        }
                    }
                }

                // AUTH and HELLO: inside MULTI they are queued, and run
                // when EXEC runs the transaction, as in Redis (#550).
                "AUTH" if !tx.active => commands::login::Login {
                    acl_store: &acl_store,
                    acl_log: &acl_log,
                    client_registry: &client_registry,
                    client_id,
                    peer_addr: &peer_addr,
                    user: &mut authenticated_user,
                    key_restricted: &mut restricted.key,
                    cmd_restricted: &mut restricted.cmd,
                }
                .auth(&cmd),

                "HELLO" if !tx.active => {
                    let reply = commands::login::Login {
                        acl_store: &acl_store,
                        acl_log: &acl_log,
                        client_registry: &client_registry,
                        client_id,
                        peer_addr: &peer_addr,
                        user: &mut authenticated_user,
                        key_restricted: &mut restricted.key,
                        cmd_restricted: &mut restricted.cmd,
                    }
                    .hello(
                        &cmd,
                        &mut resp_version,
                        &repl_state,
                        cluster_state.enabled,
                    );
                    // Counted here: the commands below are not.
                    crate::cmdstats::record("HELLO", &cmd, &reply, started.elapsed());
                    crate::output_limits::append_reply(
                        &mut combined,
                        &reply,
                        &mut due,
                        pubsub.limits(),
                    );
                    parse_offset += consumed;
                    continue;
                }

                // WAITAOF and WAIT: inside MULTI they are queued, and EXEC
                // answers them without waiting, as in Redis (#499).
                "WAITAOF" if !tx.active => {
                    if cmd.len() < 4 {
                        b"-ERR wrong number of arguments for 'waitaof' command\r\n".to_vec()
                    } else if let Some(refusal) =
                        crate::replication::stale::refusal(&repl_state, "WAITAOF", &cmd)
                    {
                        refusal
                    } else if let Err(refusal) = crate::replication::waitaof_args(&cmd) {
                        refusal
                    } else if !aof_enabled
                        && !crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
                    {
                        // Nothing goes to an AOF, so nothing is on disk by
                        // one: it answered that the write was (#137). On at
                        // the start, or turned on since by `CONFIG SET`.
                        let num_local = std::str::from_utf8(cmd[1])
                            .ok()
                            .and_then(|s| s.parse::<i64>().ok())
                            .unwrap_or(0);
                        if num_local != 0 {
                            b"-ERR WAITAOF cannot be used when numlocal is set but appendonly is disabled.\r\n"
                                .to_vec()
                        } else {
                            b"*2\r\n:0\r\n:0\r\n".to_vec()
                        }
                    } else {
                        let timeout_ms: u64 =
                            std::str::from_utf8(cmd.get(3).copied().unwrap_or(b"0"))
                                .ok()
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(0);

                        let target = crate::aof::waitaof_target();

                        crate::aof::request_flush();

                        let deadline = tokio::time::Instant::now()
                            + tokio::time::Duration::from_millis(if timeout_ms == 0 {
                                u64::MAX
                            } else {
                                timeout_ms
                            });
                        let role_epoch = crate::commands::blocking::role_changes(&repl_state);

                        let blocked_at = Instant::now();
                        let waited = tokio::select! {
                            biased;
                            reply = async {
                                loop {
                                    // Ended, as every blocked client is, when
                                    // this node becomes a replica (#591).
                                    if crate::commands::blocking::role_changes(&repl_state)
                                        != role_epoch
                                    {
                                        break crate::commands::blocking::ROLE_CHANGED.to_vec();
                                    }
                                    let fsynced = crate::aof::AOF_FSYNCED
                                        .load(std::sync::atomic::Ordering::Relaxed);
                                    // As Redis: 1 once the write is on disk here,
                                    // whatever `numlocal` asked for.
                                    if fsynced >= target {
                                        break b"*2\r\n:1\r\n:0\r\n".to_vec();
                                    }
                                    if tokio::time::Instant::now() >= deadline {
                                        break b"*2\r\n:0\r\n:0\r\n".to_vec();
                                    }
                                    // Async sleep — yields to tokio scheduler, lets AOF writer task run
                                    tokio::time::sleep(tokio::time::Duration::from_millis(1)).await;
                                }
                            } => Some(reply),
                            () = until_gone(
                                &mut reader,
                                ReadAhead {
                                    carried: &mut carried,
                                    carried_from,
                                    held_elsewhere: lengths.len
                                        - (parse_offset + consumed),
                                },
                                &mut kill_rx,
                                &activity,
                            ) => None,
                        };
                        waited_for = blocked_at.elapsed();
                        match waited {
                            Some(reply) if reply == crate::commands::blocking::ROLE_CHANGED => {
                                crate::output_limits::append_reply(
                                    &mut combined,
                                    &reply,
                                    &mut due,
                                    pubsub.limits(),
                                );
                                quit_requested = true;
                                break;
                            }
                            Some(reply) => reply,
                            // The client has gone: there is nobody to answer.
                            None => {
                                quit_requested = true;
                                break;
                            }
                        }
                    }
                }

                "WAIT" if !tx.active => {
                    let stale = (cmd.len() == 3)
                        .then(|| crate::replication::stale::refusal(&repl_state, "WAIT", &cmd))
                        .flatten();
                    match stale.map_or_else(
                        || crate::replication::wait_args(&cmd, repl_state.is_slave()),
                        Err,
                    ) {
                        Err(refusal) => refusal,
                        Ok((wanted, timeout_ms)) => {
                            // A blocked client while it waits, as in Redis:
                            // `b` in CLIENT LIST, counted in
                            // `blocked_clients`, and ended by CLIENT UNBLOCK.
                            let (unblock_tx, unblock_rx) = tokio::sync::oneshot::channel();
                            let _blocked = (wanted > 0).then(|| {
                                client_registry.blocked_in(client_id, unblock_tx, timeout_ms > 0)
                            });
                            // Counted in `blocked_clients` until the command
                            // has been counted in `commandstats`, after this
                            // arm (#896).
                            if wanted > 0 {
                                blocking_slot.hold_count(Some(
                                    crate::commands::blocking::BlockedCount::enter(),
                                ));
                            }
                            let blocked_at = Instant::now();
                            let waited = tokio::select! {
                                biased;
                                reply = crate::replication::wait_for_replicas(
                                    &repl_state,
                                    &hub_tx,
                                    wanted,
                                    timeout_ms,
                                    unblock_rx,
                                ) => Some(reply),
                                () = until_gone(
                                    &mut reader,
                                    ReadAhead {
                                        carried: &mut carried,
                                        carried_from,
                                        held_elsewhere: lengths.len
                                            - (parse_offset + consumed),
                                    },
                                    &mut kill_rx,
                                    &activity,
                                ) => None,
                            };
                            waited_for = blocked_at.elapsed();
                            match waited {
                                Some(end) if end.close => {
                                    // This master became a replica: told so,
                                    // and closed, as Redis closes it.
                                    crate::output_limits::append_reply(
                                        &mut combined,
                                        &end.reply,
                                        &mut due,
                                        pubsub.limits(),
                                    );
                                    parse_offset += consumed;
                                    quit_requested = true;
                                    break;
                                }
                                Some(end) => end.reply,
                                // The client has gone: there is nobody to answer.
                                None => {
                                    quit_requested = true;
                                    break;
                                }
                            }
                        }
                    }
                }

                _ if tx.active => {
                    // Inside a transaction — queue, don't execute. In a
                    // cluster the command is routed now: one that belongs to
                    // another node is refused, and takes the transaction
                    // with it.
                    //
                    // So is one that is no command at all, or has the wrong
                    // number of arguments, or arrives while a script has the
                    // server busy.
                    let refusal = commands::transaction::queue_refusal(
                        &cmd_name,
                        &cmd,
                        config.enable_debug_command,
                        &peer_addr,
                        &repl_state,
                    )
                    .or_else(|| {
                        crate::cluster::routing::queue_refusal(
                            &crate::cluster::routing::Caller {
                                cluster: &cluster_state,
                                registry: &client_registry,
                                client_id,
                                store: &store,
                                db: selected_db,
                                ipv6: peer_ipv6,
                            },
                            &cmd,
                        )
                    });
                    match refusal {
                        Some(refusal) => {
                            tx.aborted = true;
                            refusal
                        }
                        None => {
                            tx.queue_command(&cmd);
                            if transaction_past_limit(&tx, client_id) {
                                combined.extend_from_slice(b"+QUEUED\r\n");
                                parse_offset += consumed;
                                quit_requested = true;
                                break;
                            }
                            b"+QUEUED\r\n".to_vec()
                        }
                    }
                }

                _ => {
                    let raw_cmd = cmd.clone();

                    #[cfg(feature = "lua")]
                    let (result, elapsed_us) =
                        if crate::commands::lua_command_runs_long_sync_vm(cmd.as_slice()) {
                            // Made once for the connection and kept: it is two dozen shared
                            // handles, each counted up to copy and down to drop, and a script
                            // needs none of them copied to run on this thread. Made again if
                            // the connection has become another user, or
                            // flagged itself `CLIENT NO-TOUCH`, since (#566).
                            let user_now = authenticated_user.as_deref().unwrap_or("default");
                            if lua_env.as_ref().is_some_and(|env| {
                                env.authenticated_user != user_now
                                    || env.no_touch
                                        != (resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0)
                            }) {
                                lua_env = None;
                            }
                            let env = &*lua_env.get_or_insert_with(|| {
                                crate::lua_vm_blocking::ClientExecEnv::snapshot(
                                    &store,
                                    &lastsave,
                                    crate::lua_vm_blocking::AofBridge::Tokio(aof_tx.clone()),
                                    &config,
                                    &started_at,
                                    &index_store,
                                    &dict_store,
                                    &wait_table,
                                    &ts_index,
                                    &pubsub,
                                    &hub_tx,
                                    &repl_state,
                                    &watch_registry,
                                    &client_registry,
                                    &acl_store,
                                    &acl_log,
                                    &slowlog,
                                    &latency,
                                    &compaction_tx,
                                    &cluster_state,
                                    &monitor_registry,
                                    &tracking_table,
                                    &peer_addr,
                                    client_id,
                                    resp_version & crate::commands::ctx::RESP_NO_TOUCH != 0,
                                    authenticated_user.as_deref().unwrap_or("default"),
                                )
                            });
                            crate::lua_vm_blocking::run_lua_vm_blocking(
                                cmd.as_slice(),
                                &mut selected_db,
                                env,
                                crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed),
                                resp_version & RESP_VERSION,
                                &mut script_waits,
                            )
                            .await
                        } else {
                            let cmd_start = std::time::Instant::now();
                            let r = commands::execute_command(Ctx {
                                cmd,
                                store: &store,
                                lastsave: &lastsave,
                                selected_db: &mut selected_db,
                                aof_tx: &aof_tx,
                                aof_enabled: crate::aof::AOF_ENABLED
                                    .load(std::sync::atomic::Ordering::Relaxed),
                                config: &config,
                                started_at: &started_at,
                                index_store: &index_store,
                                dict_store: &dict_store,
                                wait_table: &wait_table,
                                ts_index: &ts_index,
                                pubsub: &pubsub,
                                hub_tx: &hub_tx,
                                repl_state: &repl_state,
                                watch_registry: watch_registry.as_ref(),
                                client_id,
                                client_registry: &client_registry,
                                resp: resp_version,
                                acl_store: &acl_store,
                                acl_log: &acl_log,
                                slowlog: &slowlog,
                                latency: &latency,
                                compaction_tx: &compaction_tx,
                                cluster: &cluster_state,
                                bypass_cluster_check: false,
                                apply_replication: false,
                                skip_write_side_effects: false,
                                peer_addr: &peer_addr,
                                peer_ipv6,
                                monitor_registry: &monitor_registry,
                                authenticated_user: authenticated_user
                                    .as_deref()
                                    .unwrap_or("default"),
                                tracking_table: &tracking_table,
                                blocking: None,
                            });
                            (r, cmd_start.elapsed().as_micros() as u64)
                        };

                    #[cfg(not(feature = "lua"))]
                    let (result, elapsed_us) = {
                        let cmd_start = std::time::Instant::now();
                        let r = commands::execute_command(Ctx {
                            cmd,
                            store: &store,
                            lastsave: &lastsave,
                            selected_db: &mut selected_db,
                            aof_tx: &aof_tx,
                            aof_enabled: crate::aof::AOF_ENABLED
                                .load(std::sync::atomic::Ordering::Relaxed),
                            config: &config,
                            started_at: &started_at,
                            index_store: &index_store,
                            dict_store: &dict_store,
                            wait_table: &wait_table,
                            ts_index: &ts_index,
                            pubsub: &pubsub,
                            hub_tx: &hub_tx,
                            repl_state: &repl_state,
                            watch_registry: watch_registry.as_ref(),
                            client_id,
                            client_registry: &client_registry,
                            resp: resp_version,
                            acl_store: &acl_store,
                            acl_log: &acl_log,
                            slowlog: &slowlog,
                            latency: &latency,
                            compaction_tx: &compaction_tx,
                            cluster: &cluster_state,
                            bypass_cluster_check: false,
                            apply_replication: false,
                            skip_write_side_effects: false,
                            peer_addr: &peer_addr,
                            peer_ipv6,
                            monitor_registry: &monitor_registry,
                            authenticated_user: authenticated_user.as_deref().unwrap_or("default"),
                            tracking_table: &tracking_table,
                            blocking: None,
                        });
                        (r, cmd_start.elapsed().as_micros() as u64)
                    };

                    // Not a write a pause sent back: it is timed when it runs.
                    if elapsed_us >= slowlog.threshold_us() && !crate::pause::is_held(&result) {
                        let client_name = client_registry
                            .get(client_id)
                            .map(|info| info.name.clone())
                            .unwrap_or_default();

                        slowlog.record(&raw_cmd, elapsed_us, &peer_addr, client_name);
                    }

                    result
                }
            };
            // Sent back to wait for the scripts running beside others: asleep,
            // as an `EXEC` (`exec_waits_for_scripts`); dispatched again after.
            #[cfg(feature = "lua")]
            if crate::lua_vm_blocking::waits_for_scripts_beside(&response) {
                let waits = script_waits
                    .take()
                    .expect("a script sent back holds what it waits with");
                if std::mem::take(&mut aof_wait) {
                    crate::aof::written(&aof_tx).await;
                }
                let limit = HardLimit::new(
                    pubsub.limits(),
                    subscriptions.is_some(),
                    combined.len() + carried.len() - carried_from + unpresented,
                    client_id,
                );
                match Box::pin(script_waits_for(
                    waits,
                    &writer,
                    &mut combined,
                    subscriptions.as_ref(),
                    &mut Waiter {
                        reader: &mut reader,
                        carried: &mut carried,
                        carried_from,
                        held_elsewhere: lengths.len - (parse_offset + consumed),
                        kill_rx: &mut kill_rx,
                        client_registry: &client_registry,
                        client_id,
                        interrupted: &mut interrupted,
                        activity: &activity,
                        socket_fd,
                        repl_state: &repl_state,
                    },
                    limit,
                ))
                .await
                {
                    Some(waits) => {
                        script_waits = Some(waits);
                        due |= crate::output_limits::REDISPATCH;
                        continue 'commands;
                    }
                    None => {
                        quit_requested = true;
                        break 'commands;
                    }
                }
            }
            // A write that got past a `CLIENT PAUSE` before it was set, and
            // went no further (`pause::HELD_IN_GATE`): read again, and held.
            if crate::pause::is_held(&response) {
                due |= crate::output_limits::REDISPATCH;
                continue;
            }
            // `SHUTDOWN` that goes ahead is answered with nothing, and the
            // commands after it are not run: the batch ends here, its
            // replies are sent, and the connection waits (below).
            if let Some(failed_before) = crate::shutdown::take_requested() {
                shutdown_wait = Some((failed_before, reply_gate.drops_reply()));
                parse_offset += consumed;
                break;
            }
            // The other commands answered here, and not by `execute_command`,
            // are counted as well (`HELLO` counts itself, as it replies in
            // several places).
            if !queued_here
                && matches!(
                    cmd_name.as_str(),
                    "DISCARD" | "WATCH" | "UNWATCH" | "RESET" | "AUTH" | "WAIT" | "WAITAOF"
                )
            {
                // None of them has subcommands, so the name is all `record` needs.
                crate::cmdstats::record(
                    &cmd_name,
                    &[cmd_name.as_bytes()],
                    &response,
                    started.elapsed().saturating_sub(waited_for),
                );
                // A `WAIT` that was counted as blocked stops being, now it is.
                blocking_slot.release_count();
            }
            // MONITOR sees a transaction as it ran: `MULTI`, the commands —
            // each shown as it was run — and then `EXEC`.
            if let Some(word) = &transaction_word {
                crate::monitor::feed(
                    &monitor_registry,
                    &[word.as_slice()],
                    selected_db,
                    &peer_addr,
                );
                // And they are commands, to be counted.
                crate::cmdstats::record(
                    &cmd_name,
                    &[word.as_slice()],
                    &response,
                    std::time::Duration::ZERO,
                );
            }
            if matches!(cmd_name.as_str(), "EXEC" | "DISCARD") {
                let replies = std::mem::take(&mut tx.replies);
                if !replies.is_empty() && cmd_name == "EXEC" {
                    response = reply_gate.exec(&replies, response);
                }
                crate::cluster::routing::transaction_ended(
                    &cluster_state,
                    &client_registry,
                    client_id,
                );
            }
            // `CLIENT NO-TOUCH` writes the flag in the registry; the loop's
            // copy — what each command's `Ctx` carries — is read back only
            // after the command that can change it (#566). A `CLIENT` queued
            // in a transaction is read back as `EXEC` runs it, above, so an
            // `EXEC` does not pay for a registry lookup here.
            if cmd_name == "CLIENT" {
                resp_version = with_no_touch(resp_version, client_registry.get_no_touch(client_id));
            }
            crate::output_limits::append_reply(&mut combined, &response, &mut due, pubsub.limits());
            parse_offset += consumed;
        }
        private_query_buffer |= progress.take_private_query_buffer();
        if private_query_buffer && !was_private_query_buffer {
            last_query_buffer_activity = Instant::now();
        }
        let reserve_hint = progress.take_reserve_hint();
        if private_query_buffer
            && !was_private_query_buffer
            && buffer.capacity() < resp::parse::PRIVATE_QUERY_BUFFER_MIN_CAPACITY
        {
            buffer.reserve(
                resp::parse::PRIVATE_QUERY_BUFFER_MIN_CAPACITY.saturating_sub(buffer.len()),
            );
        }
        if reserve_hint > buffer.capacity()
            && !fed_from_carried
            && !crate::big_argument::is_cut(&buffer[parse_offset..], crate::big_argument::MIN)
        {
            buffer.reserve(reserve_hint.saturating_sub(buffer.len()));
        }
        query_buffer_peak = query_buffer_peak.max(reserve_hint);
        reply_gate.settle(&mut combined);
        crate::tracking::after_command(
            &tracking_table,
            &client_registry,
            client_id,
            &activity,
            &mut combined,
        );
        // Told what was wrong with it, and then the connection is closed:
        // there is no telling where in this stream the next request starts.
        if let Some(e) = protocol_error {
            log_verbose!(
                "Client id={client_id}: protocol error: {e} — closing the connection. The \
                 client sent something that is not RESP: often a wrong port, TLS on a \
                 plaintext port, or HTTP"
            );
            combined.extend_from_slice(format!("-ERR Protocol error: {e}\r\n").as_bytes());
            quit_requested = true;
        }

        // A request that crosses `lengths.presented` completes past it — as one
        // a read ends within did — so the turn can have run into the
        // un-offered tail: no more of it is left than is unconsumed.
        unpresented = unpresented.min(buffer.len() - parse_offset);
        read_start = parse_offset;

        if read_start == buffer.len() {
            buffer.clear();
            read_start = 0;
            // A buffer that grew to hold one large request — or a read-ahead's
            // vector handed to it — is given back at the end of the batch that
            // finished it, rather than kept at that size for the life of the
            // connection.
            if buffer.capacity() > BIG_BUFFER {
                buffer = Vec::with_capacity(4 * 1024);
                query_buffer_peak = 0;
            }
        } else {
            // A request partly held: the buffer is in use.
            unused_turns = 0;
            if request_past_limit(
                &progress,
                &buffer[read_start..],
                argument.as_ref().map_or(0, |value| value.len()),
                &tx,
                &cluster_state,
                client_id,
            ) {
                quit_requested = true;
            }
            if progress.minimum_capacity() >= crate::big_argument::MIN {
                due |= crate::output_limits::CUT;
            }
            // Only compact when we've consumed a meaningful chunk AND there's
            // data left to preserve. This amortizes the memmove cost.
            if read_start > 0 && read_start > buffer.len() / 2 {
                buffer.drain(0..read_start);
                read_start = 0;
            }
        }
        query_buffer.update(
            buffer.len().saturating_sub(read_start) + carried.len() - carried_from,
            buffer.capacity().saturating_sub(buffer.len()),
            private_query_buffer,
        );

        // One TCP write per read syscall batch (pipelining).
        activity.note_flush(combined.len(), commands_before);
        activity.note_tx(tx.active.then_some(tx.queue.len()), tx.watched_keys.len());
        // Replies to writes go out once their records are in the AOF (#147).
        if crate::aof::take_wait(&mut aof_wait, &mut aof_refused_from) {
            crate::aof::written(&aof_tx).await;
        }
        // What its commands woke and nothing has waited for yet stays for
        // the next command that reads; looks done by now are forgotten.
        blocking_slot.forget_looked();
        // `client-output-buffer-limit` (#774): replies over the hard limit,
        // or over the soft limit for longer than its seconds, end the
        // connection unwritten, as Redis drops such a client and its output.
        // Already closed for it, between two commands (#893).
        if output_limit_closed {
            break;
        }
        let mut write_within = None;
        if pubsub.limits().may_exceed(combined.len()) {
            use crate::output_limits::{Class, Verdict};
            let class = if subscriptions.is_some() {
                Class::PubSub
            } else {
                Class::Normal
            };
            match reply_limit.check(pubsub.limits(), class, combined.len()) {
                Verdict::Write => {}
                Verdict::WriteWithin(time) => write_within = Some((time, class)),
                Verdict::Close => {
                    crate::output_limits::note_disconnect(client_id, class, combined.len() as u64);
                    break;
                }
            }
        }
        let shown = combined.len() >= crate::client_registry::REPLY_OUTPUT_SHOWN_FROM;
        if shown {
            activity.set_reply_output(combined.len());
        }
        let waiting = combined.len();
        let written = match write_within {
            // Polled once here, where nearly every write finishes: the
            // client is read meanwhile only if it does not.
            None => {
                // A busy worker runs the requests that are ready before it
                // writes the replies, and then writes those of all of them
                // one after another, as Redis does: a client process that is
                // sent several is woken for the first and still awake for
                // the next, and to wake one costs the server more than to
                // run a request. The writer is held from now on: what is
                // pushed to this client meanwhile, that a key it has just
                // read is written say, follows the replies.
                let mut held = None;
                if worker_is_busy() && waiting != 0 {
                    held = writer.try_lock().ok();
                    if held.is_some() {
                        after_the_ready().await;
                    }
                }
                match std::future::poll_fn(|cx| {
                    std::task::Poll::Ready(write_at_once(&writer, held.take(), &mut combined, cx))
                })
                .await
                {
                    Ok(None) => Ok(()),
                    Err(e) => Err(e),
                    Ok(Some(begun)) => {
                        let limit = HardLimit::new(
                            pubsub.limits(),
                            subscriptions.is_some(),
                            waiting + carried.len() - carried_from + unpresented,
                            client_id,
                        );
                        let write = std::pin::pin!(write_rest(&writer, begun, &mut combined));
                        read_while_writing(
                            write,
                            &mut reader,
                            ReadAhead {
                                carried: &mut carried,
                                carried_from,
                                held_elsewhere: buffer.len() - read_start,
                            },
                            &mut kill_rx,
                            &activity,
                            limit,
                        )
                        .await
                    }
                }
            }
            Some((time, class)) => {
                let limit = HardLimit::new(
                    pubsub.limits(),
                    subscriptions.is_some(),
                    waiting + carried.len() - carried_from + unpresented,
                    client_id,
                );
                let write = std::pin::pin!(write_tcp_batch(&writer, &mut combined));
                let write = read_while_writing(
                    write,
                    &mut reader,
                    ReadAhead {
                        carried: &mut carried,
                        carried_from,
                        held_elsewhere: buffer.len() - read_start,
                    },
                    &mut kill_rx,
                    &activity,
                    limit,
                );
                match tokio::time::timeout(time, write).await {
                    Ok(written) => written,
                    Err(_) => {
                        crate::output_limits::note_disconnect(client_id, class, waiting as u64);
                        break;
                    }
                }
            }
        };
        if shown {
            activity.set_reply_output(0);
        }
        if written.is_err() {
            break;
        }
        reply_limit.drained();
        // The replies to SUBSCRIBE are out: messages may follow them.
        if let Some(subs) = &subscriptions {
            subs.flushed();
        }

        // QUIT: the +OK is on the wire now, so drop the connection.
        if quit_requested {
            break;
        }

        // A turn that gave a command the value read for it, or that ends inside
        // the next `SET`'s: cut out of the request and read here, if nothing
        // else of the connection is under way (`big_argument`).
        if due & (crate::output_limits::GIVEN | crate::output_limits::CUT) != 0 {
            if due & crate::output_limits::GIVEN != 0 {
                argument = None;
                argument_due = 0;
            }
            if due & crate::output_limits::CUT != 0
                && argument.is_none()
                && unpresented == 0
                && carried.is_empty()
                && shutdown_wait.is_none()
                && connection_handoff.is_none()
                && let Some((block, besides)) =
                    crate::big_argument::cut(&mut buffer, read_start, crate::big_argument::MIN)
            {
                progress.argument_cut_out();
                let request = &buffer[read_start..];
                let import =
                    crate::cluster::migration::is_import_data(&cluster_state, request, client_id);
                let reads = crate::big_argument::Reads {
                    activity: &activity,
                    query_buffer: &query_buffer,
                    besides,
                    counted: if import {
                        0
                    } else {
                        block.wanted() + 2 + tx.queued_bytes()
                    },
                    client_id,
                };
                // Boxed, and so polled out of line, as the other cold waits.
                let read = Box::pin(crate::big_argument::read(
                    &mut reader,
                    block,
                    reads,
                    query_buffer_idle_resize_after,
                ));
                tokio::select! {
                    read = read => match read {
                        Some(value) => argument = Some(value),
                        None => break,
                    },
                    _ = &mut kill_rx => break,
                }
                argument_due = crate::output_limits::ARGUMENT;
            }
        }

        // SHUTDOWN: what came before it is on the wire now. The connection
        // stays open, and silent, until the process exits after its final
        // save; if the shutdown fails or is aborted instead, that is the
        // reply, and what was pipelined after it is read next.
        if let Some((failed_before, silent)) = shutdown_wait {
            // Boxed: a cold wait, kept out of the connection future.
            Box::pin(crate::shutdown::failed_after(failed_before)).await;
            if !silent {
                combined.extend_from_slice(&crate::resp::write::resp_error(
                    crate::shutdown::FAILED_REPLY,
                ));
            }
            reparse = true;
            continue;
        }

        match connection_handoff {
            None => {}
            Some(ConnectionHandoff::Replica { legacy_sync, psync }) => {
                push_forwarder.abort();
                // The replica's link owns the socket from here, and closes it.
                drop(listed_socket);

                let (resp_tx, resp_rx) = mpsc::channel::<Vec<u8>>(16384);
                let write_task = spawn_mux_to_socket(Arc::clone(&writer), resp_rx);

                buffer.drain(0..read_start);
                buffer.extend_from_slice(&carried[carried_from..]);

                let listening_port = client_registry
                    .get(client_id)
                    .map(|info| info.replica_listening_port)
                    .filter(|p| *p != 0);
                let ip_address = client_registry
                    .get(client_id)
                    .map(|info| info.replica_ip_address)
                    .filter(|ip| !ip.is_empty());
                let node_id = client_registry
                    .get(client_id)
                    .and_then(|info| info.replica_node_id);
                let run_id = client_registry
                    .get(client_id)
                    .and_then(|info| info.replica_run_id);
                let vset_quant_announced = client_registry
                    .get(client_id)
                    .is_some_and(|info| info.replica_vset_quant == Some(true));
                let slot_imports_announced = client_registry
                    .get(client_id)
                    .is_some_and(|info| info.replica_slot_imports);
                let kdb_blocks_announced = client_registry
                    .get(client_id)
                    .is_some_and(|info| info.replica_kdb_blocks);
                let empty_lines_announced = client_registry
                    .get(client_id)
                    .is_some_and(|info| info.replica_empty_lines);
                // A replica's link from here: `flags=S`, `TYPE replica`, as
                // Redis lists it (#595).
                client_registry.update(client_id, |info| {
                    info.push_tx = None;
                    info.flags = "S".to_string();
                });

                crate::replication::replica_client::handle_replica_connection(
                    reader,
                    Arc::clone(&writer),
                    resp_tx,
                    write_task,
                    store,
                    lastsave,
                    aof_tx,
                    crate::aof::AOF_ENABLED.load(std::sync::atomic::Ordering::Relaxed),
                    config,
                    started_at,
                    index_store,
                    dict_store,
                    wait_table,
                    ts_index,
                    pubsub,
                    hub_tx,
                    repl_state,
                    peer_addr.clone(),
                    legacy_sync,
                    buffer,
                    listening_port,
                    ip_address,
                    node_id,
                    run_id,
                    psync,
                    vset_quant_announced,
                    slot_imports_announced,
                    kdb_blocks_announced,
                    empty_lines_announced,
                    kill_rx,
                )
                .await?;
                return Ok(());
            }
        }
    }

    push_forwarder.abort();

    // What was kept for tracking goes with `_guard`.
    Ok(())
}
