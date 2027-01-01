//! The bytes of a segment file: its header, and the records after it. No I/O.
//!
//! The layouts are in `docs/design/tiered-storage-disk-specification.md`
//! (2.2 and 2.3). Integers are little-endian.

use super::{Expect, ExtentId, Record};
use std::error::Error;
use std::io;
use std::ops::Range;

/// The bytes of a segment's header. Zeros follow, up to its region's end.
pub const SEGMENT_HEADER_LEN: usize = 64;
/// What a record takes besides its payload: its header and its checksum.
pub const RECORD_OVERHEAD: u32 = 32;

const SEGMENT_MAGIC: [u8; 8] = *b"KIVSEG02";
const SEGMENT_VERSION: u16 = 2;
const RECORD_MAGIC: [u8; 4] = *b"KVR2";
const RECORD_VERSION: u8 = 2;
const PAYLOAD_AT: usize = 28;
const CHECKSUM_LEN: usize = 4;

/// What a segment's header says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentHeader {
    /// The bytes kept for the header. The first batch starts after them.
    pub region: u32,
    /// Batches start and end at multiples of this, a power of two.
    pub align: u32,
    /// No other segment of the tier ever has the same.
    pub number: u64,
    pub tier_id: [u8; 16],
}

impl SegmentHeader {
    /// `InvalidInput` when batches could not start where the region ends.
    pub fn encode(&self) -> io::Result<[u8; SEGMENT_HEADER_LEN]> {
        if !self.is_aligned() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut out = [0; SEGMENT_HEADER_LEN];
        out[..8].copy_from_slice(&SEGMENT_MAGIC);
        out[8..10].copy_from_slice(&SEGMENT_VERSION.to_le_bytes());
        out[12..16].copy_from_slice(&self.region.to_le_bytes());
        out[16..20].copy_from_slice(&self.align.to_le_bytes());
        out[20..28].copy_from_slice(&self.number.to_le_bytes());
        out[28..44].copy_from_slice(&self.tier_id);
        let checksum = crc32c::crc32c(&out[..60]);
        out[60..].copy_from_slice(&checksum.to_le_bytes());
        Ok(out)
    }

    /// Reads the header at the start of `bytes`. `Unsupported` when it is
    /// whole but of a format this version does not know, `InvalidData` when
    /// it is damaged. Whether the tier and the number are the right ones is
    /// for the caller to check.
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let Some(bytes) = bytes.first_chunk::<SEGMENT_HEADER_LEN>() else {
            return Err(invalid("a segment's header is cut short"));
        };
        if bytes[..8] != SEGMENT_MAGIC {
            return Err(invalid("a file is not a segment"));
        }
        if u32::from_le_bytes(field(bytes, 60)) != crc32c::crc32c(&bytes[..60]) {
            return Err(invalid("a segment header's checksum does not match"));
        }
        let version = u16::from_le_bytes(field(bytes, 8));
        let flags = u16::from_le_bytes(field(bytes, 10));
        if version != SEGMENT_VERSION || flags != 0 || bytes[44..60] != [0; 16] {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "a segment is of a format this version does not know",
            ));
        }
        let header = SegmentHeader {
            region: u32::from_le_bytes(field(bytes, 12)),
            align: u32::from_le_bytes(field(bytes, 16)),
            number: u64::from_le_bytes(field(bytes, 20)),
            tier_id: field(bytes, 28),
        };
        if !header.is_aligned() {
            return Err(invalid("a segment's header gives an impossible layout"));
        }
        Ok(header)
    }

    /// The longest payload a segment of `segment_len` bytes takes: that of a
    /// record alone in one batch. `None` when not even an empty one fits.
    pub fn max_payload(&self, segment_len: u32) -> Option<u32> {
        if !self.is_aligned() {
            return None;
        }
        let last_batch_end = segment_len - segment_len % self.align;
        last_batch_end
            .checked_sub(self.region)?
            .checked_sub(RECORD_OVERHEAD)
    }

    /// The bytes of the record at `offset`, in a segment whose records end at
    /// `end`. `InvalidData` when it does not lie between the header and `end`.
    pub fn record_range(&self, offset: u32, payload_len: u32, end: u32) -> io::Result<Range<u32>> {
        record_len(payload_len)
            .and_then(|len| offset.checked_add(len))
            .filter(|&record_end| offset >= self.region && record_end <= end)
            .map(|record_end| offset..record_end)
            .ok_or_else(|| invalid("a record lies outside its segment"))
    }

    fn is_aligned(&self) -> bool {
        self.align.is_power_of_two()
            && self.region.is_multiple_of(self.align)
            && self.region as usize >= SEGMENT_HEADER_LEN
    }
}

const MANIFEST_MAGIC: [u8; 8] = *b"KIVMAN01";
const MANIFEST_VERSION: u32 = 1;
const MANIFEST_SEGMENTS_AT: usize = 56;
const MANIFEST_SEGMENT_LEN: usize = 16;

/// What a snapshot's directory holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub tier_id: [u8; 16],
    /// Of the hashes of keys in the tier's records.
    pub seed: u64,
    /// The snapshot's own.
    pub number: u64,
    /// The highest id it names, 0 for none: a start makes its table no larger.
    pub last_id: u32,
    /// The segments it names, by their numbers from the lowest, each with the end
    /// of its synced records. What the file has after that is not the snapshot's.
    pub segments: Vec<(u64, u32)>,
}

impl Manifest {
    /// The bytes of one that names so many segments.
    pub fn len(segments: usize) -> usize {
        MANIFEST_SEGMENTS_AT + segments * MANIFEST_SEGMENT_LEN + CHECKSUM_LEN
    }

    /// The bytes of the longest one of a tier that has given out so many numbers.
    pub fn longest(numbers: u64) -> u64 {
        let segments = numbers.saturating_mul(MANIFEST_SEGMENT_LEN as u64);
        segments.saturating_add(Self::len(0) as u64)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let count = u32::try_from(self.segments.len()).map_err(io::Error::other)?;
        let mut out = Vec::new();
        out.try_reserve_exact(Self::len(self.segments.len()))?;
        out.extend_from_slice(&MANIFEST_MAGIC);
        out.extend_from_slice(&MANIFEST_VERSION.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&self.tier_id);
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&self.number.to_le_bytes());
        out.extend_from_slice(&self.last_id.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        for (number, end) in &self.segments {
            out.extend_from_slice(&number.to_le_bytes());
            out.extend_from_slice(&end.to_le_bytes());
            out.extend_from_slice(&[0; 4]);
        }
        out.extend_from_slice(&crc32c::crc32c(&out).to_le_bytes());
        Ok(out)
    }

    /// `InvalidData` when it is damaged or names a segment twice, `Unsupported`
    /// when it is whole and of a format this version does not know.
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() < Self::len(0) || bytes[..8] != MANIFEST_MAGIC {
            return Err(invalid("it is not a manifest"));
        }
        let (body, checksum) = bytes.split_at(bytes.len() - CHECKSUM_LEN);
        if u32::from_le_bytes(field(checksum, 0)) != crc32c::crc32c(body) {
            return Err(invalid("its checksum does not match"));
        }
        if u32::from_le_bytes(field(body, 8)) != MANIFEST_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "it is of a format this version does not know",
            ));
        }
        let segments = body[MANIFEST_SEGMENTS_AT..].as_chunks::<MANIFEST_SEGMENT_LEN>();
        let count = u32::from_le_bytes(field(body, 12)) as usize;
        if (segments.0.len(), segments.1.len()) != (count, 0) {
            return Err(invalid("it has another length than it says"));
        }
        let reserved = segments.0.iter().map(|segment| &segment[12..]);
        if body[52..MANIFEST_SEGMENTS_AT] != [0; 4] || reserved.into_iter().any(|r| r != [0; 4]) {
            return Err(invalid("it has something where this version has nothing"));
        }
        let segments = segments.0.iter();
        let segments: Vec<(u64, u32)> = segments
            .map(|segment| {
                let number = u64::from_le_bytes(field(segment, 0));
                (number, u32::from_le_bytes(field(segment, 8)))
            })
            .collect();
        if !segments.is_sorted_by(|a, b| a.0 < b.0) {
            return Err(invalid("its segments are not in order"));
        }
        Ok(Manifest {
            tier_id: field(body, 16),
            seed: u64::from_le_bytes(field(body, 32)),
            number: u64::from_le_bytes(field(body, 40)),
            last_id: u32::from_le_bytes(field(body, 48)),
            segments,
        })
    }
}

/// The bytes of a record with a payload this long, or `None` past `u32::MAX`.
pub fn record_len(payload_len: u32) -> Option<u32> {
    payload_len.checked_add(RECORD_OVERHEAD)
}

/// Writes a record over the whole of `out`, for the segment with the number
/// `segment`. `InvalidInput`, with nothing written, unless `out` is exactly
/// [`record_len`] long.
pub fn encode_record(
    out: &mut [u8],
    segment: u64,
    extent: ExtentId,
    record: &Record<'_>,
) -> io::Result<()> {
    let payload_len =
        u32::try_from(record.payload.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
    if !is_record_len(out.len(), payload_len) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let (body, checksum) = out.split_at_mut(out.len() - CHECKSUM_LEN);
    let (header, payload) = body.split_at_mut(PAYLOAD_AT);
    header[..4].copy_from_slice(&RECORD_MAGIC);
    header[4] = RECORD_VERSION;
    header[5] = record.kind;
    header[6..8].fill(0);
    header[8..10].copy_from_slice(&record.db.to_le_bytes());
    header[10..12].fill(0);
    header[12..20].copy_from_slice(&record.key_hash.to_le_bytes());
    header[20..24].copy_from_slice(&extent.0.to_le_bytes());
    header[24..28].copy_from_slice(&payload_len.to_le_bytes());
    payload.copy_from_slice(record.payload);
    checksum.copy_from_slice(&record_checksum(segment, body).to_le_bytes());
    Ok(())
}

/// The payload of the record that `bytes` is, read from the segment with the
/// number `segment`. `InvalidData` when it is damaged, was written for another
/// segment, or is not the record `expect` describes.
pub fn decode_record<'a>(bytes: &'a [u8], segment: u64, expect: &Expect) -> io::Result<&'a [u8]> {
    if !is_record_len(bytes.len(), expect.len) {
        return Err(invalid("a record has another length than its entry says"));
    }
    let (body, checksum) = bytes.split_at(bytes.len() - CHECKSUM_LEN);
    let (header, payload) = body.split_at(PAYLOAD_AT);
    if header[..4] != RECORD_MAGIC {
        return Err(invalid("there is no record where an entry names one"));
    }
    if u32::from_le_bytes(field(checksum, 0)) != record_checksum(segment, body) {
        return Err(invalid("a record's checksum does not match"));
    }
    if header[4] != RECORD_VERSION || header[6..8] != [0; 2] || header[10..12] != [0; 2] {
        return Err(invalid(
            "a record is of a format this version does not know",
        ));
    }
    let found = Expect {
        key_hash: u64::from_le_bytes(field(header, 12)),
        db: u16::from_le_bytes(field(header, 8)),
        len: u32::from_le_bytes(field(header, 24)),
    };
    if found != *expect {
        return Err(invalid("the record is not the one its entry names"));
    }
    Ok(payload)
}

/// Where the payload is in a record's bytes, given how many they are.
pub(super) fn payload_range(record_len: usize) -> Range<usize> {
    PAYLOAD_AT..record_len - CHECKSUM_LEN
}

/// Covers the segment's number, which the record does not hold: a record that
/// an earlier segment left in a reused file does not pass for one of this.
fn record_checksum(segment: u64, body: &[u8]) -> u32 {
    crc32c::crc32c_append(crc32c::crc32c(&segment.to_le_bytes()), body)
}

fn is_record_len(len: usize, payload_len: u32) -> bool {
    record_len(payload_len).is_some_and(|record_len| record_len as usize == len)
}

pub(super) fn field<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    bytes[at..at + N].try_into().unwrap()
}

pub(super) fn invalid(what: impl Into<Box<dyn Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind::{InvalidData, InvalidInput, Unsupported};

    const SEGMENT: u64 = 0x0102_0304_0506_0708;
    const EXTENT: ExtentId = ExtentId(0x1122_3344);
    const EXPECT: Expect = Expect {
        key_hash: 0x0123_4567_89ab_cdef,
        db: 0x0203,
        len: 5,
    };
    const HEADER: SegmentHeader = SegmentHeader {
        region: 8192,
        align: 4096,
        number: SEGMENT,
        tier_id: [
            0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad,
            0xae, 0xaf,
        ],
    };

    // Both made by a separate encoder written from the specification.
    #[rustfmt::skip]
    const HEADER_BYTES: [u8; 64] = [
        b'K', b'I', b'V', b'S', b'E', b'G', b'0', b'2',
        0x02, 0x00, 0x00, 0x00, // version, flags
        0x00, 0x20, 0x00, 0x00, 0x00, 0x10, 0x00, 0x00, // region, alignment
        0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, // number
        0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, // tier id
        0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // reserved
        0x48, 0x7f, 0x52, 0xa8,
    ];
    #[rustfmt::skip]
    const RECORD_BYTES: [u8; 37] = [
        b'K', b'V', b'R', b'2',
        0x02, 0x05, 0x00, 0x00, // version, kind, flags
        0x03, 0x02, 0x00, 0x00, // database, reserved
        0xef, 0xcd, 0xab, 0x89, 0x67, 0x45, 0x23, 0x01, // key hash
        0x44, 0x33, 0x22, 0x11, // extent
        0x05, 0x00, 0x00, 0x00, // payload length
        b'v', b'a', b'l', b'u', b'e',
        0xf1, 0x57, 0xcc, 0x0a,
    ];

    // Made by a separate encoder written from the specification.
    #[rustfmt::skip]
    const MANIFEST_BYTES: [u8; 92] = [
        0x4b, 0x49, 0x56, 0x4d, 0x41, 0x4e, 0x30, 0x31,
        0x01, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00,
        0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
        0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf,
        0xef, 0xcd, 0xab, 0x89, 0x67, 0x45, 0x23, 0x01,
        0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01,
        0x44, 0x33, 0x22, 0x11, 0x00, 0x00, 0x00, 0x00,
        0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11,
        0x00, 0xf0, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00,
        0xe5, 0x80, 0x0e, 0x7f,
    ];

    #[test]
    fn a_manifest_has_the_specified_bytes() {
        let manifest = Manifest {
            tier_id: HEADER.tier_id,
            seed: EXPECT.key_hash,
            number: SEGMENT,
            last_id: EXTENT.0,
            segments: vec![(3, 0x2000), (0x1122_3344_5566_7788, 0xffff_f000)],
        };
        assert_eq!(manifest.encode().unwrap(), MANIFEST_BYTES);
        assert_eq!(Manifest::decode(&MANIFEST_BYTES).unwrap(), manifest);
        assert_eq!(Manifest::len(2), MANIFEST_BYTES.len());
        let kind = |bytes: &[u8]| Manifest::decode(bytes).unwrap_err().kind();
        for len in 0..MANIFEST_BYTES.len() {
            assert_eq!(kind(&MANIFEST_BYTES[..len]), InvalidData, "{len}");
        }
        for bit in 0..MANIFEST_BYTES.len() * 8 {
            let mut bytes = MANIFEST_BYTES;
            bytes[bit / 8] ^= 1 << (bit % 8);
            assert_eq!(kind(&bytes), InvalidData, "bit {bit}");
        }
        // Whole, and not one that this version writes.
        let changed = |at: usize, byte| {
            let mut bytes = MANIFEST_BYTES;
            bytes[at] = byte;
            let end = bytes.len() - 4;
            let checksum = crc32c::crc32c(&bytes[..end]);
            bytes[end..].copy_from_slice(&checksum.to_le_bytes());
            kind(&bytes)
        };
        assert_eq!(changed(8, 2), Unsupported);
        assert_eq!(changed(12, 1), InvalidData, "a segment too many");
        assert_eq!(changed(63, 0xff), InvalidData, "not in order");
        for reserved in [52..56, 68..72, 84..88] {
            for at in reserved {
                assert_eq!(changed(at, 1), InvalidData, "byte {at}");
            }
        }
    }

    fn encode(segment: u64, payload: &[u8]) -> Vec<u8> {
        // Not zeros: a pooled buffer holds what was in it before.
        let mut out = vec![0xff; payload.len() + RECORD_OVERHEAD as usize];
        let record = Record {
            key_hash: EXPECT.key_hash,
            db: EXPECT.db,
            kind: 5,
            payload,
        };
        encode_record(&mut out, segment, EXTENT, &record).unwrap();
        out
    }

    fn refused(bytes: &[u8], segment: u64, expect: &Expect) -> String {
        let error = decode_record(bytes, segment, expect).unwrap_err();
        assert_eq!(error.kind(), InvalidData);
        error.to_string()
    }

    fn payload(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 31 + i / 256) as u8).collect()
    }

    /// CRC32C a bit at a time, from its polynomial alone.
    fn reference_crc32c(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |crc, &byte| {
            (0..8).fold(crc ^ u32::from(byte), |crc, _| {
                (crc >> 1) ^ (0x82f6_3b78 & (crc & 1).wrapping_neg())
            })
        })
    }

    #[test]
    fn a_segment_header_has_the_specified_bytes() {
        assert_eq!(HEADER.encode().unwrap(), HEADER_BYTES);
        assert_eq!(SegmentHeader::decode(&HEADER_BYTES).unwrap(), HEADER);
        let mut region = vec![0; 8192];
        region[..64].copy_from_slice(&HEADER_BYTES);
        assert_eq!(SegmentHeader::decode(&region).unwrap(), HEADER);
    }

    #[test]
    fn a_record_has_the_specified_bytes() {
        assert_eq!(encode(SEGMENT, b"value"), RECORD_BYTES);
        let read = decode_record(&RECORD_BYTES, SEGMENT, &EXPECT).unwrap();
        assert_eq!(read, b"value");
        assert_eq!(read.as_ptr(), RECORD_BYTES[28..].as_ptr(), "not a copy");
    }

    #[test]
    fn records_read_back() {
        for len in [0, 1, 3, 4, 5, 1024, 4064, 4065, 65_535, 65_536, 100_003] {
            let payload = payload(len);
            let bytes = encode(SEGMENT, &payload);
            let expect = Expect {
                len: len as u32,
                ..EXPECT
            };
            assert_eq!(bytes.len(), record_len(len as u32).unwrap() as usize);
            assert_eq!(decode_record(&bytes, SEGMENT, &expect).unwrap(), payload);
        }
        for (key_hash, db, segment) in [(0, 0, 0), (u64::MAX, u16::MAX, u64::MAX)] {
            let expect = Expect {
                key_hash,
                db,
                len: 1,
            };
            let record = Record {
                key_hash,
                db,
                kind: u8::MAX,
                payload: b"x",
            };
            let mut out = [0xff; 33];
            encode_record(&mut out, segment, ExtentId(u32::MAX), &record).unwrap();
            assert_eq!(decode_record(&out, segment, &expect).unwrap(), b"x");
        }
    }

    #[test]
    fn every_changed_bit_is_refused() {
        for bit in 0..RECORD_BYTES.len() * 8 {
            let mut bytes = RECORD_BYTES;
            bytes[bit / 8] ^= 1 << (bit % 8);
            refused(&bytes, SEGMENT, &EXPECT);
        }
        for bit in 0..HEADER_BYTES.len() * 8 {
            let mut bytes = HEADER_BYTES;
            bytes[bit / 8] ^= 1 << (bit % 8);
            let error = SegmentHeader::decode(&bytes).unwrap_err();
            assert_eq!(error.kind(), InvalidData, "bit {bit}");
        }
    }

    #[test]
    fn a_cut_or_longer_record_is_refused() {
        for len in 0..RECORD_BYTES.len() {
            refused(&RECORD_BYTES[..len], SEGMENT, &EXPECT);
        }
        refused(&[&RECORD_BYTES[..], &[0]].concat(), SEGMENT, &EXPECT);
        for len in 0..HEADER_BYTES.len() {
            let error = SegmentHeader::decode(&HEADER_BYTES[..len]).unwrap_err();
            assert_eq!(error.kind(), InvalidData);
        }
    }

    #[test]
    fn a_record_of_another_key_database_or_length_is_refused() {
        let another = "the record is not the one its entry names";
        let key_hash = EXPECT.key_hash ^ 1 << 63;
        let expect = Expect { key_hash, ..EXPECT };
        assert_eq!(refused(&RECORD_BYTES, SEGMENT, &expect), another);
        let expect = Expect {
            db: 0x0202,
            ..EXPECT
        };
        assert_eq!(refused(&RECORD_BYTES, SEGMENT, &expect), another);
        for len in [0, 4, 6, u32::MAX] {
            refused(&RECORD_BYTES, SEGMENT, &Expect { len, ..EXPECT });
        }
        // A byte too many, which its checksum covers.
        let mut longer = [&RECORD_BYTES[..33], &[0]].concat();
        let checksum = record_checksum(SEGMENT, &longer);
        longer.extend_from_slice(&checksum.to_le_bytes());
        refused(&longer, SEGMENT, &EXPECT);
        // As many bytes as the entry expects, whose header gives another length.
        for len in [4u32, 6, u32::MAX] {
            let bytes = resealed(24, &len.to_le_bytes());
            assert_eq!(refused(&bytes, SEGMENT, &EXPECT), another);
        }
    }

    /// The golden record with some of its header changed and a checksum that
    /// matches.
    fn resealed(at: usize, change: &[u8]) -> [u8; 37] {
        let mut bytes = RECORD_BYTES;
        bytes[at..at + change.len()].copy_from_slice(change);
        let checksum = record_checksum(SEGMENT, &bytes[..33]);
        bytes[33..].copy_from_slice(&checksum.to_le_bytes());
        bytes
    }

    #[test]
    fn a_format_it_does_not_know_is_refused() {
        let error = refused(&resealed(0, b"KVR1"), SEGMENT, &EXPECT);
        assert_eq!(error, "there is no record where an entry names one");
        // Version, both bytes of the flags, both reserved bytes.
        for (at, value) in [(4, 1), (4, 3), (6, 1), (7, 1), (10, 1), (11, 1)] {
            let error = refused(&resealed(at, &[value]), SEGMENT, &EXPECT);
            assert_eq!(error, "a record is of a format this version does not know");
        }
        // The kind is the engine's: any is taken.
        assert!(decode_record(&resealed(5, &[0xff]), SEGMENT, &EXPECT).is_ok());

        let header = |at: usize, value: u8| {
            let mut bytes = HEADER_BYTES;
            bytes[at] = value;
            let checksum = crc32c::crc32c(&bytes[..60]);
            bytes[60..].copy_from_slice(&checksum.to_le_bytes());
            SegmentHeader::decode(&bytes).map_err(|e| e.kind())
        };
        for (at, value) in [(8, 1), (9, 1), (10, 1), (11, 1), (44, 1), (59, 1)] {
            assert_eq!(header(at, value), Err(Unsupported), "byte {at}");
        }
        assert_eq!(header(7, b'1'), Err(InvalidData), "the magic");
        // A region of 8193 bytes, and an alignment of 4097.
        assert_eq!(header(12, 1), Err(InvalidData));
        assert_eq!(header(16, 1), Err(InvalidData));
    }

    #[test]
    fn a_record_an_earlier_segment_left_is_refused() {
        let stale = encode(SEGMENT, b"value");
        let fresh = encode(SEGMENT + 1, b"value");
        assert_eq!(stale[..33], fresh[..33], "only the checksum tells");
        assert_eq!(fresh[33..], [0x01, 0xb2, 0x25, 0xb3]);
        for segment in [0, SEGMENT - 1, SEGMENT + 1, SEGMENT ^ 1 << 63, u64::MAX] {
            let error = refused(&stale, segment, &EXPECT);
            assert_eq!(error, "a record's checksum does not match");
        }
    }

    #[test]
    fn a_record_lies_between_the_header_and_the_end() {
        let range = |offset, len, end| {
            HEADER
                .record_range(offset, len, end)
                .map_err(|e| e.kind())
                .ok()
        };
        assert_eq!(range(8192, 5, 8229), Some(8192..8229));
        assert_eq!(
            range(8193, 0, 8225),
            Some(8193..8225),
            "packed, not aligned"
        );
        assert_eq!(range(8192, 5, 8228), None, "crosses the end");
        assert_eq!(range(8191, 5, 9000), None, "starts in the header");
        assert_eq!(range(0, 5, 9000), None);
        assert_eq!(range(8192, 0, 0), None);
        let last = u32::MAX - 32;
        assert_eq!(range(last, 0, u32::MAX), Some(last..u32::MAX));
        for (offset, len) in [
            (last + 1, 0),
            (last, 1),
            (u32::MAX, u32::MAX),
            (8192, u32::MAX),
            (8192, u32::MAX - 32),
        ] {
            assert_eq!(range(offset, len, u32::MAX), None, "{offset} + {len}");
        }
        assert_eq!(record_len(u32::MAX - 32), Some(u32::MAX));
        assert_eq!(record_len(u32::MAX - 31), None);
    }

    #[test]
    fn the_longest_payload_fills_the_last_batch() {
        let segment_len = 8192 + 2 * 4096;
        let max = HEADER.max_payload(segment_len).unwrap();
        assert_eq!(max, 2 * 4096 - 32);
        let range = HEADER.record_range(8192, max, segment_len).unwrap();
        assert_eq!(range, 8192..segment_len);
        assert!(HEADER.record_range(8192, max + 1, segment_len).is_err());
        let payload = payload(max as usize);
        let bytes = encode(SEGMENT, &payload);
        let expect = Expect { len: max, ..EXPECT };
        assert_eq!(bytes.len(), range.len());
        assert_eq!(decode_record(&bytes, SEGMENT, &expect).unwrap(), payload);

        // What is left past the last whole batch is not used.
        assert_eq!(HEADER.max_payload(segment_len + 4095), Some(max));
        assert_eq!(HEADER.max_payload(segment_len - 1), Some(4096 - 32));
        assert_eq!(
            HEADER.max_payload(u32::MAX),
            Some(u32::MAX - 4095 - 8192 - 32)
        );
        for too_short in [0, 4096, 8192, 8192 + 4095] {
            assert_eq!(HEADER.max_payload(too_short), None);
        }
        let small = SegmentHeader {
            region: 64,
            align: 16,
            ..HEADER
        };
        assert_eq!(small.max_payload(64 + 32), Some(0));
        assert_eq!(small.max_payload(64 + 31), None);
    }

    #[test]
    fn an_impossible_layout_is_refused() {
        for (region, align) in [
            (8192, 0),
            (8190, 4095),
            (4096, 8192),
            (6144, 4096),
            (32, 32),
        ] {
            let header = SegmentHeader {
                region,
                align,
                ..HEADER
            };
            assert_eq!(header.encode().unwrap_err().kind(), InvalidInput);
            assert_eq!(header.max_payload(1 << 20), None);
        }
    }

    #[test]
    fn a_buffer_of_another_length_is_left_alone() {
        let record = Record {
            key_hash: 0,
            db: 0,
            kind: 0,
            payload: b"value",
        };
        for len in [0, 5, 32, 36, 38] {
            let mut out = vec![0xff; len];
            let error = encode_record(&mut out, SEGMENT, EXTENT, &record).unwrap_err();
            assert_eq!(error.kind(), InvalidInput);
            assert!(out.iter().all(|&byte| byte == 0xff));
        }
    }

    #[test]
    fn the_checksum_is_crc32c() {
        // RFC 3720, B.4.
        let ascending: Vec<u8> = (0..32).collect();
        let descending: Vec<u8> = (0..32).rev().collect();
        for (bytes, crc) in [
            (&[0; 32][..], 0x8a91_36aa),
            (&[0xff; 32], 0x62a8_ab43),
            (&ascending, 0x46dd_794e),
            (&descending, 0x113f_db5c),
            (b"123456789", 0xe306_9283),
        ] {
            assert_eq!(reference_crc32c(bytes), crc);
            assert_eq!(crc32c::crc32c(bytes), crc);
        }
        // Around the 3 * 256 and 3 * 8192 bytes that crc32c takes at a time,
        // from each place in a word.
        let bytes = payload(25_000);
        for len in (0..64)
            .chain(760..780)
            .chain([1052, 4092, 24_570, 24_576, 24_990])
        {
            for start in 0..8 {
                let body = &bytes[start..start + len];
                let covered = [&SEGMENT.to_le_bytes()[..], body].concat();
                assert_eq!(
                    record_checksum(SEGMENT, body),
                    reference_crc32c(&covered),
                    "{len} bytes from {start}"
                );
            }
        }
    }
}
