fn read_line(buf: &[u8], start: usize) -> Option<(usize, &[u8])> {
    let window = &buf[start..];
    let pos = memchr::memchr(b'\r', window)?;
    if window.get(pos + 1).copied() == Some(b'\n') {
        Some((start + pos + 2, &buf[start..start + pos]))
    } else {
        None
    }
}

pub fn parse_resp_command(buf: &[u8]) -> Option<(usize, Vec<&[u8]>)> {
    if buf.is_empty() || buf[0] != b'*' {
        return None;
    }

    let (mut idx, count_line) = read_line(buf, 1)?;
    let count = parse_number(count_line)?;
    // Not `with_capacity(count)`: the count is whatever the peer wrote.
    let mut parts: Vec<&[u8]> = Vec::with_capacity(count.min(64));

    for _ in 0..count {
        if idx >= buf.len() || buf[idx] != b'$' {
            return None;
        }

        let (next, len_line) = read_line(buf, idx + 1)?;
        let bulk_len = parse_number(len_line)?;
        idx = next;

        if buf.len() - idx < bulk_len.saturating_add(2) {
            return None;
        }

        let data = &buf[idx..idx + bulk_len];
        idx += bulk_len;

        if buf[idx] != b'\r' || buf[idx + 1] != b'\n' {
            return None;
        }
        idx += 2;

        parts.push(data);
    }

    Some((idx, parts))
}

/// Whether `buf`, what a replica holds of its master's stream once every
/// whole command in it has been taken, can still be the start of a command.
///
/// [`parse_resp_command`] answers "not yet" to anything it cannot read, so a
/// stream sent from a position that is not where the replica stands — the
/// middle of a command — is waited on for ever. This tells the two apart: it
/// is false as soon as what has arrived cannot begin `*<count>` followed by
/// `$<length>` arguments. No limit is put on the numbers; the peer is a
/// server.
pub fn can_start_command(buf: &[u8]) -> bool {
    /// A decimal line from `at`: its value and where the next one begins,
    /// `Ok(None)` if it has not arrived in full, `Err` if it is not one.
    fn number(buf: &[u8], at: usize) -> Result<Option<(usize, usize)>, ()> {
        let mut value: usize = 0;
        let mut idx = at;
        loop {
            let Some(&b) = buf.get(idx) else {
                return Ok(None);
            };
            match b {
                b'0'..=b'9' => {
                    value = value
                        .checked_mul(10)
                        .and_then(|v| v.checked_add((b - b'0') as usize))
                        .ok_or(())?;
                }
                b'\r' if idx > at => break,
                _ => return Err(()),
            }
            idx += 1;
        }
        match buf.get(idx + 1) {
            None => Ok(None),
            Some(b'\n') => Ok(Some((value, idx + 2))),
            Some(_) => Err(()),
        }
    }

    match buf.first() {
        None => return true,
        Some(b'*') => {}
        Some(_) => return false,
    }
    let (count, mut idx) = match number(buf, 1) {
        Ok(Some(n)) => n,
        Ok(None) => return true,
        Err(()) => return false,
    };
    for _ in 0..count {
        match buf.get(idx) {
            None => return true,
            Some(b'$') => {}
            Some(_) => return false,
        }
        let (len, data) = match number(buf, idx + 1) {
            Ok(Some(n)) => n,
            Ok(None) => return true,
            Err(()) => return false,
        };
        let Some(end) = data.checked_add(len) else {
            return false;
        };
        if end >= buf.len() {
            return true;
        }
        if buf[end] != b'\r' || buf.get(end + 1).is_some_and(|b| *b != b'\n') {
            return false;
        }
        idx = end + 2;
    }
    true
}

// ── Requests from clients ─────────────────────────────────────────────────────
//
// What a client sends is not to be trusted to be a request. The parser above
// answers "not yet" to everything it cannot read, which is right for the
// replication link — the peer is a server, and what it has sent so far is
// the start of something well formed. A client that sends `*3000000000` or
// a megabyte with no line end in it is not going to complete a request, and
// "not yet" there means a connection that waits for ever while its buffer
// grows. (And the first of those used to be an allocation of that many
// arguments' worth of memory, which took the server down.)
//
// So for clients there are three answers: a request, not yet, and *never* —
// with Redis's limits and Redis's words for what is wrong. The connection
// replies `-ERR Protocol error: …` and closes.

/// The longest line: an inline request, or the count that begins a request
/// or an argument.
const LINE_MAX: usize = 64 * 1024;
/// The longest argument (Redis's `proto-max-bulk-len`).
const BULK_MAX: i64 = 512 * 1024 * 1024;
pub const BIG_ARG: usize = 32 * 1024;
/// Redis allocates at least this much space after a client needs a private
/// query buffer.
pub const PRIVATE_QUERY_BUFFER_MIN_CAPACITY: usize = 16 * 1024;
/// Redis resizes buffers only after they have grown beyond this allocation.
pub const QUERY_BUFFER_RESIZE_THRESHOLD: usize = 32 * 1024;
/// Redis only considers query buffers with more than this much spare space.
pub const QUERY_BUFFER_MIN_SPARE_FOR_RESIZE: usize = 4 * 1024;
/// Redis's client cron samples query-buffer peaks about ten times per second.
pub const QUERY_BUFFER_PEAK_SAMPLE_INTERVAL: std::time::Duration =
    std::time::Duration::from_millis(100);
/// Redis releases or trims an idle private query buffer after this interval.
#[cfg(test)]
pub const QUERY_BUFFER_IDLE_RESIZE_AFTER: std::time::Duration = std::time::Duration::from_secs(2);
/// The most one request may come to in all, its arguments that have arrived
/// included, unless `client-query-buffer-limit` is higher.
pub const REQUEST_MAX: usize = 1024 * 1024 * 1024;
/// The lowest `client-query-buffer-limit` can be set to: below it, the
/// setting is not looked up.
pub const QUERY_BUFFER_LIMIT_MIN: usize = 1024 * 1024;
/// What a client that has not authenticated may send, as in Redis: a request
/// of at most this many arguments...
const UNAUTHENTICATED_ARGS_MAX: i64 = 10;
/// ...each of at most this many bytes.
const UNAUTHENTICATED_BULK_MAX: i64 = 16 * 1024;

/// What is wrong with what the client sent.
pub type ProtocolError = String;

type Request<'a> = (usize, Vec<&'a [u8]>);

/// A decimal number, as Redis reads one: digits, with an optional `-`.
fn parse_integer(bytes: &[u8]) -> Option<i64> {
    let (negative, digits) = match bytes.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, bytes),
    };
    if digits.is_empty() {
        return None;
    }
    let mut n: i64 = 0;
    for &b in digits {
        if !b.is_ascii_digit() {
            return None;
        }
        n = n.checked_mul(10)?.checked_add((b - b'0') as i64)?;
    }
    Some(if negative { -n } else { n })
}

/// The number in the header line `from` begins with, and how long that line is
/// with its end, if it is `sigil` and one to three digits, as nearly every
/// header is. Any other line, and one near the end of what has arrived, is
/// for the search that reads them all.
#[inline(always)]
fn short_header(from: &[u8], sigil: u8) -> Option<(usize, usize)> {
    short_header_in(u64::from_le_bytes(*from.first_chunk()?), sigil)
}

/// [`short_header`] of a line whose first 8 bytes are `word`.
#[inline(always)]
fn short_header_in(word: u64, sigil: u8) -> Option<(usize, usize)> {
    let at = |i: u32| (word >> (8 * i)) as u8;
    let digit = |i: u32| usize::from(at(i).wrapping_sub(b'0'));
    let first = digit(1);
    if at(0) != sigil || first > 9 {
        return None;
    }
    if at(2) == b'\r' {
        return Some((first, 4));
    }
    let second = digit(2);
    if second > 9 {
        return None;
    }
    if at(3) == b'\r' {
        return Some((first * 10 + second, 5));
    }
    let third = digit(3);
    if third > 9 || at(4) != b'\r' {
        return None;
    }
    Some((first * 100 + second * 10 + third, 6))
}

/// A `$` header line as it was read last: the same line again, as the lengths
/// in a pipeline mostly are, is told by one comparison.
struct Seen {
    word: u64,
    mask: u64,
    len: usize,
    line: usize,
}

impl Seen {
    const NOTHING: Seen = Seen {
        word: 1,
        mask: 0,
        len: 0,
        line: 0,
    };

    /// Read the line whose first 8 bytes are `word`: whether it is a short one.
    #[inline(always)]
    fn read(&mut self, word: u64) -> bool {
        if word & self.mask == self.word {
            return true;
        }
        let Some((len, line)) = short_header_in(word, b'$') else {
            return false;
        };
        let mask = u64::MAX >> (64 - 8 * line);
        *self = Seen {
            word: word & mask,
            mask,
            len,
            line,
        };
        true
    }
}

/// Call `ask` with the key (the first argument after the command's name) of
/// each request in `requests` after the first, which is about to run, up to
/// `most` requests in all. Returns how many bytes those take. It ends at the
/// first that has a header that is not short, or has less than 32 bytes
/// after it begins: the last of a pipeline is not worth a look of its own.
#[inline(always)]
pub fn next_keys(requests: &[u8], most: usize, mut ask: impl FnMut(&[u8])) -> usize {
    /// The longest beginning of a request, up to its key's header, that is
    /// known again: with a name of up to 14 letters.
    const START: usize = 24;
    let word = |at: usize| {
        let word = requests.get(at..at + 8)?;
        Some(u64::from_le_bytes(word.try_into().unwrap()))
    };
    // How the last request begins, up to its key's header: how long that is
    // (8 at least), its first and its last 8 bytes, and how many arguments
    // the request has. The requests of a pipeline are mostly of one command.
    let (mut start, mut first, mut last, mut arguments) = (8, 0, 0, 0);
    let (mut key, mut other) = (Seen::NOTHING, Seen::NOTHING);
    let mut at = 0;
    'requests: for request in 0..most {
        let Some(head) = requests
            .get(at..)
            .and_then(|rest| rest.first_chunk::<{ START + 8 }>())
        else {
            break;
        };
        // SAFETY: asked only for 0 and for up to `start`, which is `START` at
        // most: 8 bytes from there are in `head`.
        let of = |at: usize| unsafe {
            debug_assert!(at <= START);
            u64::from_le_bytes(head.as_ptr().add(at).cast::<[u8; 8]>().read())
        };
        if of(0) != first || of(start - 8) != last {
            let Some((count, line)) = short_header_in(of(0), b'*') else {
                break;
            };
            let Some((name, name_line)) = short_header_in(of(line), b'$') else {
                break;
            };
            let end = line + name_line + name + 2;
            if count == 0 || end > START {
                break;
            }
            // `*1\r\n$1\r\nx\r\n`, the shortest, is 11 bytes.
            (start, first, last, arguments) = (end, of(0), of(end - 8), count);
        }
        let mut next = at + start;
        if arguments > 1 {
            if !key.read(of(start)) {
                break;
            }
            let from = next + key.line;
            next = from + key.len + 2;
            if request > 0 {
                let Some(key) = requests.get(from..next - 2) else {
                    break;
                };
                ask(key);
            }
            for _ in 2..arguments {
                if !word(next).is_some_and(|word| other.read(word)) {
                    break 'requests;
                }
                next += other.line + other.len + 2;
            }
        }
        at = next;
    }
    at
}

fn parse_multibulk<'a>(
    buf: &'a [u8],
    progress: Option<&mut Progress>,
) -> Result<Option<Request<'a>>, ProtocolError> {
    let mut progress = progress;
    let (count, mut idx) = if let Some((count, line)) = short_header(buf, b'*') {
        (count as i64, line)
    } else {
        let Some(cr) = memchr::memchr(b'\r', buf) else {
            if buf.len() > LINE_MAX {
                return Err("too big mbulk count string".into());
            }
            if let Some(progress) = progress.as_deref_mut() {
                progress.waiting_for(0, 0);
            }
            return Ok(None);
        };
        if cr + 1 >= buf.len() {
            if let Some(progress) = progress.as_deref_mut() {
                progress.waiting_for(0, 0);
            }
            return Ok(None);
        }
        let count = parse_integer(&buf[1..cr])
            .filter(|count| *count <= i32::MAX as i64)
            .ok_or("invalid multibulk length")?;
        (count, cr + 2)
    };
    // `*0` and `*-1` are requests for nothing.
    if count <= 0 {
        return Ok(Some((idx, Vec::new())));
    }
    // A size known when this is compiled takes a third of the instructions.
    let mut parts: Vec<&[u8]> = if count <= 4 {
        Vec::with_capacity(4)
    } else {
        Vec::with_capacity((count as usize).min(64))
    };
    for argument in 0..count {
        let argument_start = idx;
        if idx >= buf.len() {
            if let Some(progress) = progress.as_deref_mut() {
                progress.waiting_for(argument_start, count - argument);
            }
            return Ok(None);
        }
        if let Some((len, line)) = short_header(&buf[idx..], b'$')
            && idx + line + len + 2 <= buf.len()
        {
            idx += line;
            parts.push(&buf[idx..idx + len]);
            idx += len + 2;
            continue;
        }
        let Some(cr) = memchr::memchr(b'\r', &buf[idx..]) else {
            if buf.len() - idx > LINE_MAX {
                return Err("too big bulk count string".into());
            }
            if let Some(progress) = progress.as_deref_mut() {
                progress.waiting_for(argument_start, count - argument);
            }
            return Ok(None);
        };
        if buf[idx] != b'$' {
            let got = if buf[idx].is_ascii_graphic() {
                buf[idx] as char
            } else {
                '?'
            };
            return Err(format!("expected '$', got '{got}'"));
        }
        let line_end = idx + cr;
        if line_end + 1 >= buf.len() {
            if let Some(progress) = progress.as_deref_mut() {
                progress.waiting_for(argument_start, count - argument);
            }
            return Ok(None);
        }
        let len = parse_integer(&buf[idx + 1..line_end])
            .filter(|len| (0..=BULK_MAX).contains(len))
            .ok_or("invalid bulk length")? as usize;
        idx = line_end + 2;
        if len >= BIG_ARG
            && let Some(progress) = progress.as_deref_mut()
        {
            progress.large_bulk(len + 2);
        }
        if idx + len + 2 > buf.len() {
            if let Some(progress) = progress.as_deref_mut() {
                progress.waiting_for(argument_start, count - argument);
            }
            return Ok(None);
        }
        parts.push(&buf[idx..idx + len]);
        idx += len + 2;
    }
    Ok(Some((idx, parts)))
}

/// The first `n` arguments of the request `buf` begins with, if they have
/// arrived, whether or not the rest has.
pub fn first_arguments(buf: &[u8], n: usize) -> Option<Vec<&[u8]>> {
    let (mut at, count) = read_line(buf.strip_prefix(b"*")?, 0)?;
    if parse_number(count)? < n {
        return None;
    }
    at += 1;
    let mut arguments = Vec::with_capacity(n);
    for _ in 0..n {
        if buf.get(at) != Some(&b'$') {
            return None;
        }
        let (start, len) = read_line(buf, at + 1)?;
        let end = start.checked_add(parse_number(len)?)?;
        arguments.push(buf.get(start..end)?);
        at = end.checked_add(2)?;
    }
    Some(arguments)
}

/// The next request in `buf`, if all of it has arrived.
pub fn parse_request(buf: &[u8]) -> Result<Option<Request<'_>>, ProtocolError> {
    match buf.first() {
        None => Ok(None),
        Some(b'*') => parse_multibulk(buf, None),
        Some(_) => match parse_inline_command(buf) {
            Some(request) => Ok(Some(request)),
            None if buf.len() > LINE_MAX => Err("too big inline request".into()),
            None => Ok(None),
        },
    }
}

fn parse_request_with_progress<'a>(
    buf: &'a [u8],
    progress: &mut Progress,
) -> Result<Option<Request<'a>>, ProtocolError> {
    match buf.first() {
        None => Ok(None),
        Some(b'*') => parse_multibulk(buf, Some(progress)),
        Some(_) => {
            let request = parse_inline_command(buf);
            if request.is_none() {
                progress.waiting = true;
                progress.private_query_buffer = true;
            }
            Ok(request)
        }
    }
}

/// The arguments of an inline request, as Redis splits one: words apart at
/// white space, with `"double quotes"` — inside which `\n`, `\xHH` and the
/// like are what they are in C — and `'single quotes'`, which take
/// everything as it is but `\'`. `None` if a quote is left open, or closed
/// in the middle of a word.
fn split_quoted(line: &[u8]) -> Option<Vec<Vec<u8>>> {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut args = Vec::new();
    let mut i = 0;
    loop {
        while i < line.len() && line[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= line.len() {
            return Some(args);
        }
        let mut arg = Vec::new();
        let (mut in_double, mut in_single) = (false, false);
        loop {
            let at = line.get(i).copied();
            if in_double {
                match at {
                    None => return None,
                    Some(b'\\') if line.get(i + 1) == Some(&b'x') => {
                        match (
                            line.get(i + 2).copied().and_then(hex),
                            line.get(i + 3).copied().and_then(hex),
                        ) {
                            (Some(high), Some(low)) => {
                                arg.push(high * 16 + low);
                                i += 3;
                            }
                            // Not a byte in hex: an `x`.
                            _ => {
                                arg.push(b'x');
                                i += 1;
                            }
                        }
                    }
                    Some(b'\\') if i + 1 < line.len() => {
                        i += 1;
                        arg.push(match line[i] {
                            b'n' => b'\n',
                            b'r' => b'\r',
                            b't' => b'\t',
                            b'b' => 0x08,
                            b'a' => 0x07,
                            other => other,
                        });
                    }
                    Some(b'"') => {
                        // A closing quote ends the word.
                        if line
                            .get(i + 1)
                            .is_some_and(|next| !next.is_ascii_whitespace())
                        {
                            return None;
                        }
                        i += 1;
                        break;
                    }
                    Some(byte) => arg.push(byte),
                }
            } else if in_single {
                match at {
                    None => return None,
                    Some(b'\\') if line.get(i + 1) == Some(&b'\'') => {
                        i += 1;
                        arg.push(b'\'');
                    }
                    Some(b'\'') => {
                        if line
                            .get(i + 1)
                            .is_some_and(|next| !next.is_ascii_whitespace())
                        {
                            return None;
                        }
                        i += 1;
                        break;
                    }
                    Some(byte) => arg.push(byte),
                }
            } else {
                match at {
                    None => break,
                    Some(byte) if byte.is_ascii_whitespace() || byte == 0 => break,
                    Some(b'"') => in_double = true,
                    Some(b'\'') => in_single = true,
                    Some(byte) => arg.push(byte),
                }
            }
            i += 1;
        }
        args.push(arg);
    }
}

/// What a connection loop takes of its buffer at the start of a turn, kept
/// as the turn's requests are read: each is a length or a position measured
/// from the buffer's start. A request of the turn borrows the buffer while
/// it runs, so the loop cannot look at the buffer again until it is done;
/// and putting a quoted inline request into the other form where it stands
/// (see [`next_request`]) makes it longer, or with escapes shorter, and
/// moves what is behind it. [`Progress::next_inline_request`] moves these
/// with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lengths {
    /// The buffer's length.
    pub len: usize,
    /// Where what is offered to the parser this turn ends: a request is
    /// begun only before it.
    pub presented: usize,
    /// The buffer's length, and what is still to run of what was read ahead
    /// besides.
    pub queued: usize,
    /// The buffer's spare capacity.
    pub free: usize,
}

impl Lengths {
    /// The `line` bytes at `at` have been put, where they stood, into
    /// `framed` bytes: the buffer is now `len` long, with `capacity`.
    fn rewritten(&mut self, at: usize, line: usize, framed: usize, len: usize, capacity: usize) {
        let end = at + line;
        // A position behind the line moves with it. One within it is where
        // the request crosses the end of what is offered: it still does.
        let moved = |pos: usize| {
            if pos >= end {
                pos - line + framed
            } else {
                pos.min(at + framed)
            }
        };
        self.presented = moved(self.presented);
        self.queued = moved(self.queued);
        self.len = len;
        self.free = capacity - len;
    }
}

/// How far the request that has begun arriving, and has not all arrived, has
/// been read: where its next argument begins, and how many are still to come.
///
/// A request of many arguments arrives in many reads. Read from its beginning
/// after each, it would be read again and again, which comes to the square of
/// its size: a client could keep the thread busy for hours with one request.
/// So it is read from where the last look at it stopped, and as a whole only
/// once it has all arrived.
///
/// One for each connection, handed to [`Progress::next_request`] each time.
/// A request that arrives in one read (most do) is read once, as before.
#[derive(Default)]
pub struct Progress {
    /// The last look found the request had not all arrived.
    waiting: bool,
    /// Where, from the request's beginning, its next argument begins; 0
    /// before the count that begins it has been read.
    at: usize,
    /// How many arguments are still to come.
    left: i64,
    /// Whether an incomplete request has detached this client's buffer from
    /// the reusable query-buffer path.
    private_query_buffer: bool,
    /// Capacity needed for a declared large bulk argument, including its
    /// trailing CRLF. The caller reserves this before the payload arrives.
    reserve_hint: usize,
    /// Largest capacity required by a declared bulk argument while parsing it.
    minimum_capacity: usize,
}

impl Progress {
    /// [`next_request`], from where the last look at this request stopped.
    /// A client that has not `authenticated` is held to Redis's limits for one.
    /// The connection loops, which keep [`Lengths`] of `buf`, look at the
    /// first byte themselves, and read with
    /// [`next_resp_request`](Self::next_resp_request) or
    /// [`next_inline_request`](Self::next_inline_request).
    #[cfg(test)]
    pub fn next_request<'a>(
        &mut self,
        buf: &'a mut Vec<u8>,
        at: usize,
        authenticated: bool,
    ) -> Result<Option<Request<'a>>, ProtocolError> {
        if buf.get(at) == Some(&b'*') {
            self.next_resp_request(buf, at, authenticated)
        } else {
            self.next_inline_request(buf, at, &mut Lengths::default())
        }
    }

    /// The request at `at`, which begins with `*`, from where the last look
    /// at it stopped. A client that has not `authenticated` is held to
    /// Redis's limits for one.
    #[inline]
    pub fn next_resp_request<'a>(
        &mut self,
        buf: &'a mut [u8],
        at: usize,
        authenticated: bool,
    ) -> Result<Option<Request<'a>>, ProtocolError> {
        if self.waiting || !authenticated {
            if !self.whole(&buf[at..], authenticated)? {
                self.waiting = true;
                self.private_query_buffer = true;
                return Ok(None);
            }
            self.clear_request_scan();
        }

        let request = if authenticated {
            parse_request_with_progress(&buf[at..], self)?
        } else {
            parse_request(&buf[at..])?
        };
        if request.is_some() {
            self.clear_request_scan();
        }
        Ok(request)
    }

    /// The inline request at `at` (see [`next_request`]).
    /// `lengths`, the caller's of `buf`, are moved with what putting a
    /// quoted request into the other form moves.
    pub fn next_inline_request<'a>(
        &mut self,
        buf: &'a mut Vec<u8>,
        at: usize,
        lengths: &mut Lengths,
    ) -> Result<Option<Request<'a>>, ProtocolError> {
        let has_request_bytes = at < buf.len();
        if let Some((line, framed)) = frame_quoted(buf, at)? {
            lengths.rewritten(at, line, framed, buf.len(), buf.capacity());
        }
        let request = parse_request(&buf[at..]);
        if matches!(request, Ok(None)) && has_request_bytes {
            self.waiting = true;
            self.private_query_buffer = true;
        } else {
            self.clear_request_scan();
        }
        request
    }

    /// What the request that is still arriving, which `request` begins with,
    /// needs held unread before it can go on, and what it holds in all;
    /// `None` when none is.
    ///
    /// The first is what `client-query-buffer-limit` binds, as in Redis: the
    /// argument still arriving, by the length it declares. The arguments
    /// that have arrived whole are not counted, so a request of many can
    /// come to more than the limit. An argument past the least the limit can
    /// be is longer than a read, so a turn always ends inside it, and how
    /// its bytes are split between reads decides nothing.
    ///
    /// Asked by the connection loops at the end of a turn that leaves a
    /// request partly held.
    pub fn held(&self, request: &[u8]) -> Option<(usize, usize)> {
        if !self.waiting {
            return None;
        }
        let argument = request.get(self.at..).unwrap_or_default();
        let declared = match argument.first() {
            Some(b'$') => memchr::memchr(b'\r', argument)
                .and_then(|cr| parse_integer(&argument[1..cr]))
                .and_then(|len| usize::try_from(len).ok())
                .map(|len| len.saturating_add(2)),
            _ => None,
        };
        Some((declared.unwrap_or(argument.len()), request.len()))
    }

    fn waiting_for(&mut self, at: usize, left: i64) {
        self.waiting = true;
        self.private_query_buffer = true;
        self.at = at;
        self.left = left;
    }

    fn large_bulk(&mut self, required_capacity: usize) {
        self.private_query_buffer = true;
        if required_capacity > self.minimum_capacity {
            self.reserve_hint = required_capacity;
            self.minimum_capacity = required_capacity;
        }
    }

    fn clear_request_scan(&mut self) {
        self.waiting = false;
        self.at = 0;
        self.left = 0;
        self.reserve_hint = 0;
        self.minimum_capacity = 0;
    }

    #[cfg(test)]
    fn uses_private_query_buffer(&self) -> bool {
        self.private_query_buffer
    }

    pub fn take_private_query_buffer(&mut self) -> bool {
        std::mem::take(&mut self.private_query_buffer)
    }

    pub fn take_reserve_hint(&mut self) -> usize {
        std::mem::take(&mut self.reserve_hint)
    }

    /// The large argument that is arriving has been cut out of the request
    /// (`big_argument`): it goes on as one with an empty argument there, for
    /// which no room is asked.
    pub fn argument_cut_out(&mut self) {
        self.reserve_hint = 0;
        self.minimum_capacity = 0;
    }

    /// Capacity Redis protects from peak-based shrinking while a bulk is in
    /// progress. Idle trimming may still release the excess as Redis does.
    pub fn minimum_capacity(&self) -> usize {
        self.minimum_capacity
    }

    /// Whether `request` may have all arrived. `true` also when something in
    /// it is not as it should be: [`parse_request`] then says what.
    fn whole(&mut self, request: &[u8], authenticated: bool) -> Result<bool, ProtocolError> {
        if self.at == 0 {
            let Some(cr) = memchr::memchr(b'\r', request) else {
                return Ok(request.len() > LINE_MAX);
            };
            if cr + 1 >= request.len() {
                return Ok(false);
            }
            let Some(count) = parse_integer(&request[1..cr]) else {
                return Ok(true);
            };
            if !authenticated && count > UNAUTHENTICATED_ARGS_MAX {
                return Err("unauthenticated multibulk length".into());
            }
            self.at = cr + 2;
            self.left = count;
        }
        while self.left > 0 {
            let Some(rest) = request.get(self.at..).filter(|rest| !rest.is_empty()) else {
                return Ok(false);
            };
            if rest[0] != b'$' {
                return Ok(true);
            }
            let Some(cr) = memchr::memchr(b'\r', rest) else {
                return Ok(rest.len() > LINE_MAX);
            };
            if cr + 1 >= rest.len() {
                return Ok(false);
            }
            let Some(len) = parse_integer(&rest[1..cr]).filter(|len| (0..=BULK_MAX).contains(len))
            else {
                return Ok(true);
            };
            if !authenticated && len > UNAUTHENTICATED_BULK_MAX {
                return Err("unauthenticated bulk length".into());
            }
            let required_capacity = len as usize + 2;
            if len as usize >= BIG_ARG {
                self.large_bulk(required_capacity);
            }
            let end = self.at + cr + 2 + len as usize + 2;
            if end > request.len() {
                return Ok(false);
            }
            self.at = end;
            self.left -= 1;
        }
        Ok(true)
    }
}

/// Redis's query-buffer maintenance step. Idle private buffers are released or
/// trimmed; active oversized buffers are trimmed when their recent peak is
/// less than half their allocation.
///
/// `read_start` marks consumed bytes still preceding the unread query data.
/// Returns true when the buffer was resized. `private` is cleared only when an
/// empty buffer is released.
#[cfg(test)]
fn resize_private_query_buffer(
    buffer: &mut Vec<u8>,
    read_start: usize,
    private: &mut bool,
    idle_for: std::time::Duration,
    recent_peak: usize,
    minimum_capacity: usize,
) -> bool {
    resize_private_query_buffer_after(
        buffer,
        read_start,
        private,
        idle_for,
        QUERY_BUFFER_IDLE_RESIZE_AFTER,
        recent_peak,
        minimum_capacity,
    )
}

pub fn resize_private_query_buffer_after(
    buffer: &mut Vec<u8>,
    read_start: usize,
    private: &mut bool,
    idle_for: std::time::Duration,
    idle_resize_after: std::time::Duration,
    recent_peak: usize,
    minimum_capacity: usize,
) -> bool {
    if !*private
        || buffer.capacity().saturating_sub(buffer.len()) <= QUERY_BUFFER_MIN_SPARE_FOR_RESIZE
    {
        return false;
    }

    let idle = idle_for > idle_resize_after;
    let should_trim_for_peak = !idle
        && buffer.capacity() > QUERY_BUFFER_RESIZE_THRESHOLD
        && buffer.capacity() / 2 > recent_peak;
    if !idle && !should_trim_for_peak {
        return false;
    }

    let read_start = read_start.min(buffer.len());
    if read_start > 0 {
        buffer.drain(..read_start);
    }
    if idle && buffer.is_empty() {
        *buffer = Vec::new();
        *private = false;
        return true;
    }

    // Redis preserves the recent peak, and the current bulk length, while
    // trimming an active buffer. Idle buffers instead shrink to their current
    // unread contents.
    let target_capacity = if idle {
        buffer.len()
    } else {
        buffer.len().max(recent_peak).max(minimum_capacity)
    };
    // Rebuild so the consumed prefix is gone and excess capacity is actually
    // relinquished, even if Vec::shrink_to_fit is a no-op for an allocator's
    // size class.
    let mut compacted = Vec::with_capacity(target_capacity);
    compacted.extend_from_slice(buffer);
    *buffer = compacted;
    true
}

/// The next request in `buf`, from `at` on.
///
/// An inline request with quoted arguments cannot be handed out as slices
/// of the buffer: what is between the quotes is not what the argument is.
/// Such a request is first put, where it stands in the buffer, into the
/// other form — a count, and each argument with its length — and read as
/// that. What follows it in the buffer moves by the difference.
pub fn next_request(buf: &mut Vec<u8>, at: usize) -> Result<Option<Request<'_>>, ProtocolError> {
    frame_quoted(buf, at)?;
    parse_request(&buf[at..])
}

/// Puts the inline request at `at`, if it has all arrived and has quoted
/// arguments, into the other form where it stands (see [`next_request`]):
/// how long its line was and how long it is now, if it did.
fn frame_quoted(buf: &mut Vec<u8>, at: usize) -> Result<Option<(usize, usize)>, ProtocolError> {
    let pending = &buf[at..];
    if pending.first().is_some_and(|first| *first != b'*')
        && let Some(end) = memchr::memchr(b'\n', pending)
        && pending[..end].iter().any(|b| *b == b'"' || *b == b'\'')
    {
        let args = split_quoted(&pending[..end]).ok_or("unbalanced quotes in request")?;
        let mut framed = format!("*{}\r\n", args.len()).into_bytes();
        for arg in &args {
            framed.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
            framed.extend_from_slice(arg);
            framed.extend_from_slice(b"\r\n");
        }
        let framed_len = framed.len();
        buf.splice(at..at + end + 1, framed);
        return Ok(Some((end + 1, framed_len)));
    }
    Ok(None)
}

/// Line reader for *inline* commands, which — unlike RESP framing — may be
/// terminated by a bare `\n`.
///
/// Redis's `processInlineBuffer` searches for `\n` and then drops a single
/// preceding `\r` if present; it does not require CRLF. `read_line` above
/// deliberately still does, because CRLF *is* mandatory inside a RESP frame and
/// relaxing it there would let malformed frames through.
///
/// This is not a hypothetical difference: `redis-cli --pipe`, the standard bulk
/// import path, writes inline commands separated by bare `\n`. Requiring CRLF
/// made the server sit waiting for a terminator that never arrived, so the
/// whole batch hung and then mis-parsed as one giant command
/// ("ERR wrong number of arguments"). `--pipe` did not work against kividb at
/// all.
fn read_inline_line(buf: &[u8]) -> Option<(usize, &[u8])> {
    let pos = memchr::memchr(b'\n', buf)?;
    // Strip one optional `\r` immediately before the `\n`.
    let end_of_text = if pos > 0 && buf[pos - 1] == b'\r' {
        pos - 1
    } else {
        pos
    };
    Some((pos + 1, &buf[..end_of_text]))
}

fn parse_inline_command(buf: &[u8]) -> Option<(usize, Vec<&[u8]>)> {
    let (end, line) = read_inline_line(buf)?;
    if line.is_empty() {
        return Some((end, Vec::new()));
    }
    let mut parts: Vec<&[u8]> = Vec::new();
    for w in line.split(|&b| b == b' ' || b == b'\t') {
        if !w.is_empty() {
            parts.push(w);
        }
    }
    Some((end, parts))
}

/// [`parse_request`], for a caller with nothing to say to a peer that sends
/// something else.
#[cfg(test)]
pub fn parse_redis_command(buf: &[u8]) -> Option<(usize, Vec<&[u8]>)> {
    parse_request(buf).ok().flatten()
}

fn parse_number(bytes: &[u8]) -> Option<usize> {
    let mut n: usize = 0;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        n = n * 10 + (b - b'0') as usize;
    }
    Some(n)
}

#[cfg(test)]
mod inline_line_ending_tests {
    use super::*;

    fn parse_all(mut buf: &[u8]) -> Vec<Vec<Vec<u8>>> {
        let mut out = Vec::new();
        while let Some((consumed, parts)) = parse_redis_command(buf) {
            if !parts.is_empty() {
                out.push(parts.iter().map(|p| p.to_vec()).collect());
            }
            buf = &buf[consumed..];
            if buf.is_empty() {
                break;
            }
        }
        out
    }

    /// The headers of one to three digits are read apart from the others: a
    /// request cut anywhere is still arriving, and lengths on both sides of
    /// the line are read alike.
    #[test]
    fn short_and_long_headers_are_read_alike() {
        for len in [0, 1, 9, 10, 99, 100, 999, 1000, 12_345] {
            let argument = vec![b'x'; len];
            let mut request = format!("*2\r\n$4\r\nECHO\r\n${len}\r\n").into_bytes();
            request.extend_from_slice(&argument);
            request.extend_from_slice(b"\r\n");
            for cut in 0..request.len() {
                assert_eq!(parse_request(&request[..cut]), Ok(None), "{len} at {cut}");
            }
            let whole = Ok(Some((request.len(), vec![&b"ECHO"[..], &argument])));
            assert_eq!(parse_request(&request), whole);
            request.extend_from_slice(b"*1\r\n$4\r\nPING\r\n");
            assert_eq!(parse_request(&request), whole);
        }
        for wrong in [
            "*2x\r\n$1\r\na\r\n",
            "*1\r\n$1x\r\na\r\n",
            "*1\r\n$-1\r\na\r\n",
        ] {
            assert!(parse_request(wrong.as_bytes()).is_err(), "{wrong:?}");
        }
        // Zeros before a number, and as many digits as it likes.
        assert_eq!(
            parse_request(b"*01\r\n$0004\r\nPING\r\n"),
            Ok(Some((18, vec![&b"PING"[..]])))
        );
    }

    #[test]
    fn next_keys_are_those_of_the_requests_after_the_first() {
        let request = |arguments: &[&str]| {
            let mut request = format!("*{}\r\n", arguments.len());
            for argument in arguments {
                request += &format!("${}\r\n{argument}\r\n", argument.len());
            }
            request
        };
        let get = |key: &str| request(&["GET", key]);
        let keys = |requests: &str, most| {
            let mut keys = Vec::new();
            let bytes = next_keys(requests.as_bytes(), most, |k| {
                keys.push(String::from_utf8(k.to_vec()).unwrap());
            });
            (bytes, keys)
        };
        // Its end is not looked at closely: a last request that has room.
        let end = request(&["SET", "last", &"v".repeat(40)]);
        let three = get("abc") + &get("defg") + &get("hi") + &end;
        let whole = ["defg", "hi", "last"].map(String::from).to_vec();
        assert_eq!(keys(&three, 16), (three.len(), whole.clone()));
        let two = get("abc").len() + get("defg").len();
        assert_eq!(keys(&three, 2), (two, vec!["defg".to_string()]));
        // No key, a request of another shape, and nothing.
        let pings = request(&["PING"]).repeat(9);
        assert_eq!(keys(&pings, 16).1, Vec::<String>::new());
        assert!((1..=pings.len()).contains(&keys(&pings, 16).0));
        assert_eq!(keys(&"PING\r\n".repeat(9), 16), (0, vec![]));
        assert_eq!(keys("", 16), (0, vec![]));
        // Cut anywhere, only keys that have arrived whole.
        for cut in 0..three.len() {
            let (_, found) = keys(&three[..cut], 16);
            assert!(whole.starts_with(&found), "{found:?} at {cut}");
        }
        // Commands of several kinds, names of several lengths, each kind
        // twice in a row: what is known of one request is used for the next.
        let mut mixed = get("first");
        let mut wanted = Vec::new();
        let names = [
            "GET",
            "SET",
            "MGET",
            "HSET",
            "PING",
            "ZRANGEBYSCORE",
            "INCR",
            "SET",
            "X",
        ];
        for (i, name) in names.iter().flat_map(|name| [name, name]).enumerate() {
            let key = format!("key{}", "x".repeat(i * 9));
            let arguments = match *name {
                "PING" => vec![*name],
                "GET" | "INCR" => vec![*name, &key],
                "SET" => vec![*name, &key, "a value"],
                _ => vec![*name, &key, "a", "1234567890", ""],
            };
            mixed += &request(&arguments);
            wanted.extend(arguments.get(1).map(|key| key.to_string()));
        }
        mixed += &end;
        wanted.push("last".to_string());
        assert_eq!(keys(&mixed, 64), (mixed.len(), wanted));
        // A name past what is known again, and a length past what is there.
        let long = get("abc") + &request(&["A.NAME.OF.MANY.LETTERS", "key"]) + &end;
        assert_eq!(keys(&long, 16), (get("abc").len(), vec![]));
        let past = get("abc") + "*2\r\n$3\r\nGET\r\n$999\r\n" + &"x".repeat(500);
        assert_eq!(keys(&past, 16).1, Vec::<String>::new());
    }

    #[test]
    fn a_stream_from_the_middle_of_a_command_is_told_from_one_still_arriving() {
        let set = b"*3\r\n$3\r\nSET\r\n$1\r\nk\r\n$5\r\nhello\r\n";
        // Every prefix of a command is one still arriving.
        for end in 0..=set.len() {
            assert!(can_start_command(&set[..end]), "{:?}", &set[..end]);
        }
        // Every suffix but the whole command, and the empty one, is the
        // middle of one: what a replica sent the stream from the wrong
        // position holds.
        let two: Vec<u8> = [&set[..], &set[..]].concat();
        for start in 1..set.len() {
            assert!(
                !can_start_command(&two[start..]),
                "{:?}",
                String::from_utf8_lossy(&two[start..])
            );
        }
        for bad in [
            &b"*x\r\n"[..],
            b"*\r\n",
            b"*1\rX",
            b"*1\r\nSET",
            b"*1\r\n$3\r\nSETX",
            b"*1\r\n$3\r\nSET\rX",
            b"*99999999999999999999999\r\n",
        ] {
            assert!(
                !can_start_command(bad),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn what_is_not_a_request_is_refused_rather_than_waited_for() {
        let refused = |sent: &[u8]| parse_request(sent).unwrap_err();
        assert_eq!(refused(b"*3000000000\r\n"), "invalid multibulk length");
        assert_eq!(refused(b"*x\r\n"), "invalid multibulk length");
        assert_eq!(
            refused(b"*3\r\n$3\r\nSET\r\n$1\r\nx\r\nfooz\r\n"),
            "expected '$', got 'f'"
        );
        assert_eq!(refused(b"*1\r\nfoo\r\n"), "expected '$', got 'f'");
        for bad in [&b"$-10\r\n"[..], b"$2000000000\r\n", b"$blabla\r\n"] {
            let mut sent = b"*3\r\n$3\r\nSET\r\n$1\r\nx\r\n".to_vec();
            sent.extend_from_slice(bad);
            assert_eq!(refused(&sent), "invalid bulk length");
        }
        // No line end in sight, and more than a line's worth.
        assert_eq!(refused(&vec![b'a'; 70_000]), "too big inline request");
        let mut count = b"*".to_vec();
        count.extend(vec![b'1'; 70_000]);
        assert_eq!(refused(&count), "too big mbulk count string");
        // What has only not arrived yet is waited for.
        assert_eq!(parse_request(b"*2\r\n$4\r\nECHO\r\n$2\r\nh"), Ok(None));
        assert_eq!(parse_request(b"*2\r"), Ok(None));
        assert_eq!(parse_request(b"PIN"), Ok(None));
        // A count of nothing is a request for nothing.
        assert_eq!(parse_request(b"*-10\r\n"), Ok(Some((6, Vec::new()))));
        assert_eq!(parse_request(b"*0\r\nPING\r\n"), Ok(Some((4, Vec::new()))));
    }

    #[test]
    fn quoted_inline_arguments() {
        let read = |sent: &[u8]| {
            let mut buf = sent.to_vec();
            next_request(&mut buf, 0).map(|request| {
                request.map(|(_, parts)| parts.iter().map(|p| p.to_vec()).collect::<Vec<_>>())
            })
        };
        assert_eq!(
            read(b"set \"a key\" 'it''s'\r\n"),
            Err("unbalanced quotes in request".into())
        );
        assert_eq!(
            read(b"set \"a key\" 'it\\'s' \"\\x41\\n\"\r\n"),
            Ok(Some(vec![
                b"set".to_vec(),
                b"a key".to_vec(),
                b"it's".to_vec(),
                b"A\n".to_vec()
            ]))
        );
        assert_eq!(
            read(b"set \"\"\"test-key\"\"\" test-value\r\n"),
            Err("unbalanced quotes in request".into())
        );
        assert_eq!(
            read(b"set \"open\r\n"),
            Err("unbalanced quotes in request".into())
        );
        // What follows the request is left where it was.
        let mut buf = b"echo \"a b\"\nping\n".to_vec();
        let (consumed, _) = next_request(&mut buf, 0).unwrap().unwrap();
        assert_eq!(&buf[consumed..], b"ping\n");
    }

    #[test]
    fn inline_accepts_bare_lf() {
        // `redis-cli --pipe` writes exactly this: inline commands with no \r.
        let got = parse_all(b"set k1 v1\nset k2 v2\n");
        assert_eq!(
            got,
            vec![
                vec![b"set".to_vec(), b"k1".to_vec(), b"v1".to_vec()],
                vec![b"set".to_vec(), b"k2".to_vec(), b"v2".to_vec()],
            ],
            "bare-LF inline commands must parse; requiring CRLF broke redis-cli --pipe"
        );
    }

    #[test]
    fn inline_still_accepts_crlf() {
        let got = parse_all(b"SET a 1\r\nSET b 2\r\n");
        assert_eq!(
            got,
            vec![
                vec![b"SET".to_vec(), b"a".to_vec(), b"1".to_vec()],
                vec![b"SET".to_vec(), b"b".to_vec(), b"2".to_vec()],
            ],
            "CRLF inline must keep working"
        );
        // The \r must be stripped, not left on the last token.
        assert!(!got[0][2].ends_with(b"\r"));
    }

    #[test]
    fn incomplete_inline_command_waits_for_more_data() {
        // No terminator yet — the caller must be told to read more rather than
        // being handed a truncated command.
        assert!(parse_redis_command(b"SET partial").is_none());
        assert!(parse_redis_command(b"SET partial\r").is_none());
    }

    #[test]
    fn resp_framing_still_requires_crlf() {
        // The inline relaxation must NOT leak into RESP frame parsing, where
        // CRLF is mandatory. An LF-only RESP frame is malformed and must not
        // be accepted as if it were well-formed.
        assert!(
            parse_redis_command(b"*1\n$4\nPING\n").is_none(),
            "LF-only RESP frame must not parse"
        );
        assert!(parse_redis_command(b"*1\r\n$4\r\nPING\r\n").is_some());
    }

    #[test]
    fn mixed_inline_then_resp_in_one_buffer() {
        // What --pipe actually produces: bare-LF inline commands followed by a
        // CRLF RESP frame (its end-of-stream ECHO marker).
        let got = parse_all(b"set k v\n*2\r\n$4\r\nECHO\r\n$2\r\nhi\r\n");
        assert_eq!(
            got,
            vec![
                vec![b"set".to_vec(), b"k".to_vec(), b"v".to_vec()],
                vec![b"ECHO".to_vec(), b"hi".to_vec()],
            ]
        );
    }

    /// A request read a piece at a time comes out whole, and the same as at
    /// once, however it is cut.
    #[test]
    fn a_request_that_arrives_in_pieces_is_read_from_where_it_stopped() {
        let request = b"*3\r\n$3\r\nSET\r\n$3\r\nkey\r\n$11\r\nhello world\r\n*1\r\n$4\r\nPING\r\n";
        for piece in 1..request.len() {
            let mut progress = Progress::default();
            let mut buf = Vec::new();
            let mut got = Vec::new();
            let mut at = 0;
            for chunk in request.chunks(piece) {
                buf.extend_from_slice(chunk);
                while let Some((consumed, args)) =
                    progress.next_request(&mut buf, at, true).unwrap()
                {
                    got.push(args.iter().map(|a| a.to_vec()).collect::<Vec<_>>());
                    at += consumed;
                }
            }
            assert_eq!(
                got,
                vec![
                    vec![b"SET".to_vec(), b"key".to_vec(), b"hello world".to_vec()],
                    vec![b"PING".to_vec()],
                ],
                "in pieces of {piece}"
            );
        }
    }

    /// Quoted inline requests one after another, each put into the other
    /// form where it stands: the caller's lengths follow what moves, longer
    /// and shorter, and every request is read.
    #[test]
    fn lengths_follow_quoted_requests_put_into_the_other_form() {
        let escaped = "\\x41".repeat(50);
        let sent = format!(
            "SET \"a\" \"1\"\r\nSET b \"{escaped}\"\n*1\r\n$4\r\nPING\r\nGET 'a'\r\nECHO x\r\n"
        );
        let mut buf = sent.clone().into_bytes();
        // The last request is not offered yet.
        let unpresented = "ECHO x\r\n".len();
        let mut lengths = Lengths {
            len: buf.len(),
            presented: buf.len() - unpresented,
            queued: buf.len() + 7,
            free: buf.capacity() - buf.len(),
        };
        let mut progress = Progress::default();
        let mut at = 0;
        let mut got = Vec::new();
        while at < lengths.presented
            && let Some((consumed, args)) = if buf[at] == b'*' {
                progress.next_request(&mut buf, at, true)
            } else {
                progress.next_inline_request(&mut buf, at, &mut lengths)
            }
            .unwrap()
        {
            got.push(args.iter().map(|a| a.to_vec()).collect::<Vec<_>>());
            at += consumed;
        }
        assert_eq!(
            got,
            vec![
                vec![b"SET".to_vec(), b"a".to_vec(), b"1".to_vec()],
                vec![b"SET".to_vec(), b"b".to_vec(), b"A".repeat(50)],
                vec![b"PING".to_vec()],
                vec![b"GET".to_vec(), b"a".to_vec()],
            ]
        );
        assert_eq!(lengths.len, buf.len());
        assert_eq!(lengths.presented, buf.len() - unpresented);
        assert_eq!(lengths.queued, buf.len() + 7);
        assert_eq!(lengths.free, buf.capacity() - buf.len());
        assert_eq!(&buf[at..], b"ECHO x\r\n");
    }

    /// An end of what is offered within a quoted request: the request still
    /// crosses it, and nothing after it is begun.
    #[test]
    fn an_end_within_a_quoted_request_stays_within_it() {
        for line in [
            "SET \"k\" \"v\"\r\n".to_string(),
            format!("SET k \"{}\"\r\n", "\\x41".repeat(50)),
        ] {
            let mut buf = format!("{line}PING\r\n").into_bytes();
            let mut lengths = Lengths {
                len: buf.len(),
                presented: 3,
                queued: buf.len(),
                free: buf.capacity() - buf.len(),
            };
            let (consumed, _) = Progress::default()
                .next_inline_request(&mut buf, 0, &mut lengths)
                .unwrap()
                .unwrap();
            assert!(lengths.presented <= consumed, "{line}");
            assert_eq!(lengths.len, buf.len());
            assert_eq!(&buf[consumed..], b"PING\r\n");
        }
    }

    #[test]
    fn a_client_that_has_not_authenticated_is_held_to_redis_limits() {
        let mut progress = Progress::default();
        let mut buf = b"*11\r\n".to_vec();
        let err = progress.next_request(&mut buf, 0, false).unwrap_err();
        assert!(err.contains("unauthenticated multibulk length"), "{err}");

        let mut progress = Progress::default();
        let mut buf = b"*2\r\n$4\r\nAUTH\r\n$16385\r\n".to_vec();
        let err = progress.next_request(&mut buf, 0, false).unwrap_err();
        assert!(err.contains("unauthenticated bulk length"), "{err}");

        // Once authenticated, neither is a limit.
        let mut progress = Progress::default();
        let mut buf = b"*11\r\n".to_vec();
        assert!(progress.next_request(&mut buf, 0, true).unwrap().is_none());
        let mut buf = b"*2\r\n$4\r\nAUTH\r\n$3\r\npwd\r\n".to_vec();
        let mut progress = Progress::default();
        assert!(progress.next_request(&mut buf, 0, false).unwrap().is_some());
    }

    #[test]
    fn idle_private_query_buffer_is_released_or_trimmed() {
        let mut empty = Vec::with_capacity(PRIVATE_QUERY_BUFFER_MIN_CAPACITY);
        let mut private = true;
        assert!(!resize_private_query_buffer(
            &mut empty,
            0,
            &mut private,
            QUERY_BUFFER_IDLE_RESIZE_AFTER,
            0,
            0,
        ));
        assert!(
            private,
            "Redis waits for strictly more than two idle seconds"
        );

        assert!(resize_private_query_buffer(
            &mut empty,
            0,
            &mut private,
            QUERY_BUFFER_IDLE_RESIZE_AFTER + std::time::Duration::from_millis(1),
            0,
            0,
        ));
        assert!(!private);
        assert_eq!(empty.capacity(), 0);

        let mut partial = Vec::with_capacity(1024 * 1024);
        partial.extend_from_slice(b"consumed-prefix\r\npartial-request");
        let read_start = b"consumed-prefix\r\n".len();
        let mut private = true;
        let recent_peak = partial.len();
        assert!(resize_private_query_buffer(
            &mut partial,
            read_start,
            &mut private,
            QUERY_BUFFER_IDLE_RESIZE_AFTER + std::time::Duration::from_millis(1),
            recent_peak,
            0,
        ));
        assert!(private, "an incomplete request still owns a private buffer");
        assert_eq!(partial, b"partial-request");
        assert!(partial.capacity() < 1024 * 1024);
        assert!(partial.capacity() - partial.len() <= QUERY_BUFFER_MIN_SPARE_FOR_RESIZE);
    }

    #[test]
    fn peak_resize_trims_only_when_recent_peak_is_less_than_half_capacity() {
        let mut buffer = Vec::with_capacity(256 * 1024);
        buffer.extend(std::iter::repeat_n(b'x', 8 * 1024));
        let mut private = true;
        let original_capacity = buffer.capacity();

        assert!(!resize_private_query_buffer(
            &mut buffer,
            0,
            &mut private,
            std::time::Duration::from_secs(1),
            original_capacity / 2,
            0,
        ));
        assert_eq!(buffer.capacity(), original_capacity);

        assert!(resize_private_query_buffer(
            &mut buffer,
            0,
            &mut private,
            std::time::Duration::from_secs(1),
            8 * 1024,
            0,
        ));
        assert!(buffer.capacity() < original_capacity);
        assert!(buffer.capacity() >= buffer.len());
        assert!(private);
        assert_eq!(buffer, vec![b'x'; 8 * 1024]);
    }

    #[test]
    fn peak_resize_preserves_incomplete_bulk_reservation_and_unread_bytes() {
        let mut buffer = Vec::with_capacity(256 * 1024);
        buffer.extend_from_slice(b"consumed-prefix\r\npartial-bulk");
        let read_start = b"consumed-prefix\r\n".len();
        let mut private = true;

        assert!(resize_private_query_buffer(
            &mut buffer,
            read_start,
            &mut private,
            std::time::Duration::from_secs(1),
            8 * 1024,
            96 * 1024,
        ));
        assert!(buffer.capacity() >= 96 * 1024);
        assert_eq!(buffer, b"partial-bulk");
        assert!(private);
    }

    #[test]
    fn incomplete_large_bulk_header_is_reserved_only_once() {
        let mut progress = Progress::default();
        let mut buffer = b"*3\r\n$3\r\nset\r\n$1\r\na\r\n$1000000\r\n".to_vec();

        assert!(
            progress
                .next_request(&mut buffer, 0, true)
                .unwrap()
                .is_none()
        );
        assert_eq!(progress.take_reserve_hint(), 1_000_002);
        assert_eq!(progress.minimum_capacity(), 1_000_002);

        // No payload has arrived, so parsing sees the same header again. It
        // must not ask the caller to reserve that same span again.
        assert!(
            progress
                .next_request(&mut buffer, 0, true)
                .unwrap()
                .is_none()
        );
        assert_eq!(progress.take_reserve_hint(), 0);
        assert_eq!(progress.minimum_capacity(), 1_000_002);
    }

    #[test]
    fn complete_large_bulk_argument_is_detected_during_parsing() {
        let mut request = format!("*1\r\n${BIG_ARG}\r\n").into_bytes();
        request.extend(std::iter::repeat_n(b'x', BIG_ARG));
        request.extend_from_slice(b"\r\n");
        let mut progress = Progress::default();

        let (_, args) = progress
            .next_request(&mut request, 0, true)
            .unwrap()
            .expect("complete request");

        assert_eq!(args[0].len(), BIG_ARG);
        assert!(progress.uses_private_query_buffer());
        assert_eq!(progress.minimum_capacity(), 0);
        assert_eq!(progress.take_reserve_hint(), 0);
    }
}
