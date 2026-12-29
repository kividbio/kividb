//! LZF, the compression Redis applies to the strings of its RDB files and
//! `DUMP` payloads (liblzf's format), decoded.
//!
//! A compressed string carries its decompressed length. The output is grown
//! as the data produces it, up to that length and no further, and the
//! memory is asked for, not assumed. A stream that decompresses to another
//! length is refused. Every reader of such a string decodes it here: the
//! RDB strings of `snapshot`, and the probabilistic types' values in
//! `sketch::redis_module`.
//!
//! The format is a sequence of runs, each led by a control byte `c`:
//!
//! - `c < 32`: a literal run, the `c + 1` bytes that follow;
//! - otherwise a back reference: a length `c >> 5` (7 means one more byte
//!   follows to add to it), then a low byte; it copies `length + 2` bytes
//!   from `((c & 31) << 8) + low + 1` bytes back in the output, which may
//!   overlap what it writes.

use std::cell::Cell;
use std::io;

/// The longest decompressed length taken from a payload a client gives
/// `RESTORE` or `FUNCTION RESTORE`: `proto-max-bulk-len`, the longest string a client can write.
/// An RDB file and a full sync are not held to it: a Redis whose
/// `proto-max-bulk-len` is raised saves longer strings.
pub(crate) const CLIENT_MAX_LEN: usize = 512 * 1024 * 1024;

thread_local! {
    /// The longest decompressed length read on this thread now ([`at_most`]).
    static LONGEST: Cell<usize> = const { Cell::new(usize::MAX) };
}

/// Runs `f` with the compressed RDB strings read on this thread held to a
/// decompressed length of `longest`.
pub(crate) fn at_most<T>(longest: usize, f: impl FnOnce() -> T) -> T {
    struct Restore(usize);
    impl Drop for Restore {
        fn drop(&mut self) {
            LONGEST.set(self.0);
        }
    }
    let _restore = Restore(LONGEST.replace(longest));
    f()
}

/// The longest decompressed length an RDB string may have here: any, unless
/// inside [`at_most`].
pub(crate) fn longest() -> usize {
    LONGEST.get()
}

/// The room made before anything is decoded, at most (and never more than
/// the declared length): enough for any string of the usual sizes in one
/// allocation of exactly its length.
const FIRST_ROOM: usize = 64 * 1024;

fn corrupt(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("LZF string {why}"))
}

/// `input`, decompressed: exactly `declared` bytes, or an error.
pub(crate) fn decompress(input: &[u8], declared: usize) -> io::Result<Vec<u8>> {
    // Redis never compresses an empty string (nor one under 20 bytes).
    if input.is_empty() || declared == 0 {
        return Err(corrupt("is empty"));
    }
    let mut out: Vec<u8> = Vec::new();
    // Data that does not compress takes about its own size; text about
    // twice it. Past that the room grows as the data proves it needs it.
    let first = FIRST_ROOM.max(input.len().saturating_mul(2)).min(declared);
    out.try_reserve_exact(first).map_err(|_| no_memory())?;
    let mut at = 0;
    while at < input.len() {
        let ctrl = usize::from(input[at]);
        at += 1;
        if ctrl < 32 {
            let n = ctrl + 1;
            let literal = input
                .get(at..at + n)
                .ok_or_else(|| corrupt("is cut short"))?;
            room(&mut out, n, declared)?;
            out.extend_from_slice(literal);
            at += n;
        } else {
            let mut n = ctrl >> 5;
            if n == 7 {
                n += usize::from(*input.get(at).ok_or_else(|| corrupt("is cut short"))?);
                at += 1;
            }
            let low = usize::from(*input.get(at).ok_or_else(|| corrupt("is cut short"))?);
            at += 1;
            let distance = ((ctrl & 31) << 8) + low + 1;
            let n = n + 2;
            if distance > out.len() {
                return Err(corrupt("refers back past its start"));
            }
            room(&mut out, n, declared)?;
            // The bytes from `start` on repeat every `distance` bytes, the
            // ones being written too: copy what is there, then twice that,
            // and so on.
            let start = out.len() - distance;
            let mut left = n;
            while left > 0 {
                let k = left.min(out.len() - start);
                out.extend_from_within(start..start + k);
                left -= k;
            }
        }
    }
    if out.len() != declared {
        return Err(corrupt("decompresses to less than it says"));
    }
    Ok(out)
}

/// Room in `out` for `n` more bytes, which must not take it past `declared`.
#[inline]
fn room(out: &mut Vec<u8>, n: usize, declared: usize) -> io::Result<()> {
    if n > declared - out.len() {
        return Err(corrupt("decompresses to more than it says"));
    }
    if n > out.capacity() - out.len() {
        grow(out, n, declared)?;
    }
    Ok(())
}

/// Twice the room, as a `Vec` grows, but up to `declared` and no further,
/// so a string that fills its length holds no more than that.
#[cold]
fn grow(out: &mut Vec<u8>, n: usize, declared: usize) -> io::Result<()> {
    let len = out.len();
    let want = (len + n)
        .max(out.capacity().saturating_mul(2))
        .min(declared);
    out.try_reserve_exact(want - len).map_err(|_| no_memory())
}

fn no_memory() -> io::Error {
    io::Error::new(
        io::ErrorKind::OutOfMemory,
        "not enough memory to decompress an LZF string",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `f`'s result, and the most it had allocated at once (0 on a thread
    /// with no counter of its own, which has nothing to say).
    fn peak_of<R>(f: impl FnOnce() -> R) -> (R, usize) {
        let (result, peak) = crate::memory_use::peak_during(f);
        (result, peak.unwrap_or(0).max(0) as usize)
    }

    /// A small deterministic generator: the same inputs on every run.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    /// Bytes from random to very repetitive, as `kind` says.
    fn sample(rng: &mut Rng, len: usize, kind: usize) -> Vec<u8> {
        let mut v = Vec::with_capacity(len);
        match kind % 4 {
            0 => v.extend((0..len).map(|_| rng.next() as u8)),
            1 => v.resize(len, rng.next() as u8),
            2 => {
                let words: [&[u8]; 4] = [b"lorem ", b"ipsum ", b"dolor ", b"sit amet "];
                while v.len() < len {
                    v.extend_from_slice(words[rng.below(4)]);
                }
                v.truncate(len);
            }
            _ => {
                let period = 1 + rng.below(40);
                let unit: Vec<u8> = (0..period).map(|_| rng.next() as u8).collect();
                while v.len() < len {
                    let n = (len - v.len()).min(period);
                    v.extend_from_slice(&unit[..n]);
                }
            }
        }
        v
    }

    #[test]
    fn decodes_what_lzf_compresses_as_the_crate_does() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let mut checked = 0;
        for round in 0..2000 {
            let len = match round % 5 {
                0 => 1 + rng.below(64),
                1 => 1 + rng.below(4096),
                2 => 1 + rng.below(70_000),
                3 => 8191 + rng.below(3),
                _ => 1 + rng.below(300),
            };
            let data = sample(&mut rng, len, round);
            let Ok(packed) = ::lzf::compress(&data) else {
                continue; // does not compress: Redis stores it as it is
            };
            assert_eq!(
                decompress(&packed, data.len()).unwrap(),
                data,
                "round {round}"
            );
            assert_eq!(::lzf::decompress(&packed, data.len()).unwrap(), data);
            checked += 1;
        }
        assert!(checked > 1000, "{checked}");
    }

    #[test]
    fn a_string_fills_exactly_its_declared_length_and_holds_no_more() {
        let data = sample(&mut Rng(7), 3 << 20, 2);
        let packed = ::lzf::compress(&data).unwrap();
        let out = decompress(&packed, data.len()).unwrap();
        assert_eq!(out, data);
        assert_eq!(out.capacity(), data.len());
    }

    #[test]
    fn a_declared_length_is_not_reserved_before_the_data_backs_it() {
        // A literal run of 32 bytes, then a back reference repeating a byte
        // 264 times: 296 bytes, from a string that says it is 1 GiB.
        let mut packed = vec![31];
        packed.extend_from_slice(&[b'x'; 32]);
        packed.extend_from_slice(&[0xE0, 255, 0]);
        let (result, peak) = peak_of(|| decompress(&packed, 1 << 30));
        let err = result.unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("less than it says"), "{err}");
        // The first room and nothing past it.
        assert!(peak <= 2 * FIRST_ROOM, "{peak} bytes for 296");

        // More data, still far short of what it says: what is taken grows
        // with what the data produced (3 MiB), not with the 1 GiB.
        let produced = sample(&mut Rng(11), 1 << 20, 0);
        let mut packed = ::lzf::compress(&[produced.as_slice(), &[0u8; 2 << 20]].concat()).unwrap();
        packed.extend_from_slice(&[0xE0, 255, 0]);
        let (result, peak) = peak_of(|| decompress(&packed, 1 << 30));
        assert!(result.is_err());
        assert!(peak <= 8 << 20, "{peak} bytes");
    }

    #[test]
    fn a_stream_that_runs_past_its_declared_length_is_refused() {
        let data = sample(&mut Rng(3), 5000, 2);
        let packed = ::lzf::compress(&data).unwrap();
        for declared in [1, 100, 4999] {
            let err = decompress(&packed, declared).unwrap_err();
            assert!(err.to_string().contains("more than it says"), "{err}");
        }
        // A literal run alone, one byte too many.
        let err = decompress(&[2, b'a', b'b', b'c'], 2).unwrap_err();
        assert!(err.to_string().contains("more than it says"), "{err}");
    }

    #[test]
    fn a_stream_short_of_its_declared_length_is_refused() {
        let data = sample(&mut Rng(5), 5000, 3);
        let packed = ::lzf::compress(&data).unwrap();
        let err = decompress(&packed, 5001).unwrap_err();
        assert!(err.to_string().contains("less than it says"), "{err}");
    }

    #[test]
    fn a_back_reference_before_the_start_is_refused() {
        // At the very start, and one byte further back than was written.
        for packed in [&[0x20u8, 0][..], &[1, b'a', b'b', 0x20, 2][..]] {
            let err = decompress(packed, 100).unwrap_err();
            assert!(err.to_string().contains("back past its start"), "{err}");
        }
        // As far back as was written is fine.
        assert_eq!(decompress(&[1, b'a', b'b', 0x20, 1], 5).unwrap(), b"ababa");
    }

    #[test]
    fn a_truncated_stream_is_refused_wherever_it_is_cut() {
        let data = sample(&mut Rng(9), 2000, 2);
        let packed = ::lzf::compress(&data).unwrap();
        for cut in 0..packed.len() {
            assert!(
                decompress(&packed[..cut], data.len()).is_err(),
                "cut at {cut}"
            );
        }
        // Cut inside a literal run, and inside each form of back reference.
        for packed in [
            &[5u8, 1, 2][..],
            &[0, 1, 0x20][..],
            &[0, 1, 0xE0][..],
            &[0, 1, 0xE0, 3][..],
        ] {
            let err = decompress(packed, 50).unwrap_err();
            assert!(err.to_string().contains("cut short"), "{packed:?}: {err}");
        }
        assert!(decompress(&[], 1).is_err());
        assert!(decompress(&[0, 1], 0).is_err());
    }

    #[test]
    fn random_streams_decode_as_the_crate_decodes_them_or_are_refused() {
        // Valid streams with bytes changed, and bytes that were never a
        // stream: where the crate's decoder fills the declared length, this
        // one gives the same bytes; anything else is an error, never a
        // panic, and never more room than the declared length.
        let mut rng = Rng(0xdead_beef);
        let mut agreed = 0;
        for round in 0..5000 {
            let (mut packed, len) = if round % 3 == 0 {
                let bytes: Vec<u8> = (0..1 + rng.below(200)).map(|_| rng.next() as u8).collect();
                let len = bytes.len();
                (bytes, len)
            } else {
                let len = 1 + rng.below(3000);
                let data = sample(&mut rng, len, round);
                (
                    ::lzf::compress(&data).unwrap_or_else(|_| data.clone()),
                    data.len(),
                )
            };
            for _ in 0..rng.below(4) {
                let i = rng.below(packed.len());
                packed[i] = rng.next() as u8;
            }
            let declared = if round % 2 == 0 {
                len
            } else {
                1 + rng.below(8000)
            };
            let (ours, peak) = peak_of(|| decompress(&packed, declared));
            // The room, and the error if there is one.
            assert!(peak <= declared + 1024, "round {round}: {peak}");
            match ::lzf::decompress(&packed, declared) {
                Ok(theirs) if theirs.len() == declared => {
                    assert_eq!(ours.unwrap(), theirs, "round {round}");
                    agreed += 1;
                }
                _ => assert!(ours.is_err(), "round {round}"),
            }
        }
        assert!(agreed > 200, "{agreed}");
    }

    // ── Through `RESTORE`'s decoder and the RDB string reader ──────────────

    /// An RDB length.
    fn rdb_len(n: usize) -> Vec<u8> {
        match n {
            0..64 => vec![n as u8],
            64..16384 => vec![0x40 | (n >> 8) as u8, n as u8],
            _ => match u32::try_from(n) {
                Ok(n) => [&[0x80][..], &n.to_be_bytes()].concat(),
                Err(_) => [&[0x81][..], &(n as u64).to_be_bytes()].concat(),
            },
        }
    }

    /// An RDB string stored compressed: `packed`, saying it is `declared`
    /// bytes long.
    fn lzf_string(packed: &[u8], declared: usize) -> Vec<u8> {
        [
            &[0xC3][..],
            &rdb_len(packed.len()),
            &rdb_len(declared),
            packed,
        ]
        .concat()
    }

    /// `data` sealed as Redis seals a `DUMP` payload, with RDB `version`.
    fn sealed(data: &[u8], version: [u8; 2]) -> Vec<u8> {
        let mut p = [data, &version].concat();
        let crc = crate::snapshot::redis_crc64(&p);
        p.extend_from_slice(&crc.to_le_bytes());
        p
    }

    /// Literal runs of 32 bytes, `runs` of them: data that holds what it
    /// decompresses to, near enough (33 bytes for 32).
    fn literal_runs(runs: usize) -> Vec<u8> {
        let mut packed = Vec::with_capacity(runs * 33);
        for i in 0..runs {
            packed.push(31);
            packed.extend((0..32).map(|j| (i * 7 + j) as u8));
        }
        packed
    }

    #[test]
    fn restore_refuses_a_string_that_declares_far_more_than_its_data_holds() {
        use crate::snapshot::{RestoreError, restore_payload_checked};
        // 132 KiB of data, enough for the 256-to-1 rule to let it say
        // 32 MiB, which it does; it decompresses to 128 KiB.
        let packed = literal_runs(4096);
        let payload = sealed(
            &[&[0u8][..], &lzf_string(&packed, 32 << 20)].concat(),
            [12, 0],
        );
        let (result, peak) = peak_of(|| restore_payload_checked(&payload));
        assert_eq!(result.err(), Some(RestoreError::BadData));
        assert!(peak < 1 << 20, "{peak} bytes taken for a 32 MiB claim");

        // Saying what it holds, it is the string.
        let payload = sealed(
            &[&[0u8][..], &lzf_string(&packed, 4096 * 32)].concat(),
            [12, 0],
        );
        let Ok(crate::types::KiviDBValue::String(s)) = restore_payload_checked(&payload) else {
            panic!("not restored");
        };
        assert_eq!(s.len(), 4096 * 32);
    }

    #[test]
    fn a_length_limit_holds_where_it_is_set_and_nowhere_else() {
        use crate::snapshot::{RestoreError, rdb_read_string, restore_payload_checked};
        let packed = literal_runs(4096);
        let len = 4096 * 32;
        let string = lzf_string(&packed, len);
        let payload = sealed(&[&[0u8][..], &string].concat(), [12, 0]);
        let read = || rdb_read_string(&mut &string[..]).map(|s| s.len());

        // An RDB file or a full sync: no limit but the data.
        assert_eq!(read().unwrap(), len);
        assert!(restore_payload_checked(&payload).is_ok());
        // Under a limit, up to it and no further; past it the string is
        // refused before its data is read.
        assert_eq!(at_most(len, read).unwrap(), len);
        let (result, peak) = peak_of(|| at_most(len - 1, read));
        assert!(result.unwrap_err().to_string().contains("out of range"));
        assert!(peak < 4096, "{peak}");
        assert_eq!(
            at_most(len - 1, || restore_payload_checked(&payload)).err(),
            Some(RestoreError::BadData)
        );
        // The limit ends with what it was set for.
        assert_eq!(read().unwrap(), len);
    }

    /// `FUNCTION RESTORE` sets the limit for a client; a snapshot's
    /// libraries are read by the same function without one.
    #[cfg(feature = "lua")]
    #[test]
    fn a_function_dump_is_held_to_a_length_limit_where_one_is_set() {
        use crate::snapshot::redis_function_dump_sources;
        let code = format!("#!lua name=l\n--{}", "x".repeat(5000));
        let packed = ::lzf::compress(code.as_bytes()).unwrap();
        let payload = sealed(
            &[&[0xF5][..], &lzf_string(&packed, code.len())].concat(),
            [12, 0],
        );
        let read = || redis_function_dump_sources(&payload);
        assert_eq!(read(), Some(vec![code.clone()]));
        assert_eq!(at_most(code.len(), read), Some(vec![code.clone()]));
        assert_eq!(at_most(code.len() - 1, read), None);
    }

    #[test]
    fn a_length_past_512_mib_is_read_as_far_as_the_data_goes() {
        // 3 MiB of data that says it is a byte longer than a client may
        // write: without a limit the data decides, and memory follows it.
        let packed = literal_runs(3 << 15);
        let string = lzf_string(&packed, CLIENT_MAX_LEN + 1);
        let (result, peak) = peak_of(|| crate::snapshot::rdb_read_string(&mut &string[..]));
        let err = result.unwrap_err().to_string();
        assert!(err.contains("less than it says"), "{err}");
        assert!(peak < 16 << 20, "{peak}");
    }

    #[test]
    fn a_hundred_megabytes_of_zeros_still_load() {
        // As liblzf writes them: one literal zero, then back references of
        // 264 bytes one byte back (88 to 1, within the 256-to-1 rule).
        const LEN: usize = 100 << 20;
        let mut packed = vec![0u8, 0];
        let mut made = 1;
        while made < LEN {
            let n = (LEN - made).min(264);
            if n >= 9 {
                packed.extend_from_slice(&[0xE0, (n - 9) as u8, 0]);
            } else if n >= 3 {
                packed.extend_from_slice(&[((n - 2) << 5) as u8, 0]);
            } else {
                packed.push((n - 1) as u8);
                packed.extend(std::iter::repeat_n(0, n));
            }
            made += n;
        }
        let string = lzf_string(&packed, LEN);
        let (out, peak) = peak_of(|| crate::snapshot::rdb_read_string(&mut &string[..]).unwrap());
        assert_eq!(out.len(), LEN);
        assert!(out.iter().all(|&b| b == 0));
        // The string and its data, and no more room than that.
        assert_eq!(out.capacity(), LEN);
        assert!(peak <= LEN + 2 * packed.len() + 4096, "{peak}");
    }

    /// Every `DUMP` payload of the Redis fixtures.
    fn fixture_payloads() -> Vec<Vec<u8>> {
        let lines = concat!(
            include_str!("../../tests/fixtures/redis-dump-payloads.jsonl"),
            include_str!("../../tests/fixtures/redis-dump-payloads-complex.jsonl"),
        );
        lines
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                let row: serde_json::Value = serde_json::from_str(line).unwrap();
                let hex = row["hex"].as_str().unwrap();
                (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn mutated_restore_payloads_are_refused_or_read_and_take_room_for_what_they_hold() {
        use crate::snapshot::restore_payload_checked;
        let mut rng = Rng(0x5eed_1234_5678_9abc);
        let mut seeds = fixture_payloads();
        assert!(seeds.len() > 100, "{}", seeds.len());
        for payload in &seeds {
            assert!(
                restore_payload_checked(payload).is_ok(),
                "a fixture is not read"
            );
        }
        // Compressed strings, and lists and hashes whose listpacks are.
        for i in 0..20 {
            let len = 100 + rng.below(20_000);
            let data = sample(&mut rng, len, i);
            let Ok(packed) = ::lzf::compress(&data) else {
                continue;
            };
            let string = lzf_string(&packed, data.len());
            seeds.push(sealed(&[&[0u8][..], &string].concat(), [12, 0]));
            // A quicklist of one listpack node, its bytes the string's (not
            // a listpack: refused, as it should be, after decompressing).
            seeds.push(sealed(&[&[18u8, 1, 2][..], &string].concat(), [12, 0]));
        }
        let mut worst = 0f64;
        let mut read = 0;
        for round in 0..6000 {
            let seed = &seeds[rng.below(seeds.len())];
            let (data, trailer) = seed.split_at(seed.len() - 10);
            let mut data = data.to_vec();
            match rng.below(4) {
                // Bytes changed.
                0 | 1 => {
                    for _ in 0..1 + rng.below(4) {
                        let i = rng.below(data.len());
                        data[i] = rng.next() as u8;
                    }
                }
                // Cut short.
                2 => data.truncate(1 + rng.below(data.len())),
                // A length made large: a 32- or 64-bit length written over
                // the bytes at some place.
                _ => {
                    let i = rng.below(data.len());
                    let big = (rng.next() >> rng.below(64)) as usize;
                    let len = rdb_len(big.max(1 << 14));
                    data.splice(i..(i + len.len()).min(data.len()), len);
                }
            }
            let payload = sealed(&data, [trailer[0], trailer[1]]);
            let (result, peak) = peak_of(|| restore_payload_checked(&payload).map(drop));
            read += usize::from(result.is_ok());
            // What a container makes ahead for the count it is told, 65,536
            // entries at most (`hint`; the largest is 64 bytes, 4 MiB),
            // and room in proportion to the payload: LZF makes at most 88
            // bytes of 1.
            let bound = (5 << 20) + 100 * payload.len();
            assert!(
                peak <= bound,
                "round {round}: {peak} bytes for {}",
                payload.len()
            );
            worst = worst.max(peak as f64 / payload.len() as f64);
        }
        eprintln!(
            "{read} of 6000 mutated payloads read; at most {worst:.0} bytes per payload byte"
        );
    }
}
