//! What a Redis 8.12 RDB file, full sync or `DUMP` payload holds that no
//! earlier Redis writes, read into the types KiviDB has.
//!
//! - A bitmap kept as roaring containers (RDB type 33, Redis's `TYPE`
//!   `bitmap`): a string holding the same bits, as KiviDB keeps every
//!   bitmap.
//! - A hash in template form: names kept once for many hashes (opcode 0xF2,
//!   one template per record, and types 30 and 32 that name a template), or
//!   with its names inline in a `DUMP` payload (types 29 and 31). `HIMPORT`
//!   makes them, with Redis's default settings.
//! - An array (type 28, the AR* commands).
//! - A key blessed `NO-EVICT` (opcode 0xF1, `BLESS`): KiviDB has no such
//!   flag, and the key loads as any other, as a sticky Dragonfly key does.
//!
//! Every length in the data is checked against the bytes there before room
//! is made for it, and a payload that does not read whole is refused.

use super::{
    hint, lp_elements, rdb_invalid, rdb_read_length, rdb_read_plain_length, rdb_read_string,
};
use crate::types::KiviDBValue;
use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::sync::Arc;

/// The longest string KiviDB holds (Redis's default `proto-max-bulk-len`):
/// a bitmap longer than this is refused, not made.
pub(super) const BITMAP_MAX_BYTES: u64 = 512 << 20;

/// RDB type 33: the bitmap's length in bytes, then one RDB string holding
/// its set bits in the 64-bit roaring portable format (RoaringFormatSpec).
/// `key` names it in a refusal, when known.
pub(super) fn read_bitmap(r: &mut impl Read, key: Option<&str>) -> io::Result<KiviDBValue> {
    let byte_len = rdb_read_plain_length(r)?;
    if let Some(why) = too_long(byte_len, key) {
        return Err(super::rdb_extensions::unrepresentable(why));
    }
    let blob = rdb_read_string(r)?;
    let bytes = bitmap_bytes(byte_len as usize, &blob)?;
    Ok(KiviDBValue::String(crate::types::SharedBytes::from(bytes)))
}

/// Why a bitmap of `byte_len` bytes is refused: one longer than a KiviDB
/// string. Redis 8.12 keeps longer ones when `proto-max-bulk-len` is raised.
fn too_long(byte_len: u64, key: Option<&str>) -> Option<String> {
    (byte_len > BITMAP_MAX_BYTES).then(|| {
        let named = key.map(|k| format!("the key {k} is ")).unwrap_or_default();
        format!(
            "{named}a Redis 8.12 bitmap of {byte_len} bytes, longer than the 512 MiB a KiviDB \
             string holds"
        )
    })
}

/// The refusal of a `DUMP` payload's value, before it is read: a bitmap too
/// long for a KiviDB string. `None` for any other.
pub(super) fn refuse_payload(data: &[u8]) -> Option<String> {
    let (&33, mut rest) = data.split_first()? else {
        return None;
    };
    too_long(rdb_read_plain_length(&mut rest).ok()?, None)
}

/// A bitmap payload's bytes, read in order.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&end| end <= self.bytes.len())
            .ok_or_else(|| rdb_invalid("a bitmap ends before its containers do"))?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
}

/// One roaring container: the bits of 2^16 values from `base` on.
enum Container<'a> {
    /// Up to 4096 values, each a little-endian u16, ascending.
    Values(&'a [u8]),
    /// 2^16 bits, as 1024 little-endian u64 words.
    Bits(&'a [u8]),
    /// Runs: a start and a length less one, each a little-endian u16.
    Runs(&'a [u8]),
}

/// What a roaring container cookie says: 12346, no run containers, the
/// count in the next four bytes; 12347 in the low half, run containers
/// possible, the count less one in the high half.
const COOKIE_NO_RUNS: u32 = 12346;
const COOKIE_RUNS: u32 = 12347;
/// A 32-bit roaring bitmap with run containers and fewer containers than
/// this has no offset table.
const OFFSETS_FROM: usize = 4;
/// The most values an array container holds; more are a bit container.
const VALUES_MAX: usize = 4096;
const BITS_BYTES: usize = 8192;

/// The bytes of a bitmap `byte_len` long whose set bits `blob` holds: a
/// count of 32-bit buckets, then for each its high 32 bits and a 32-bit
/// roaring bitmap (a cookie, the containers' keys and counts, the offset
/// table, the containers). Bit `n` is bit `7 - n % 8` of byte `n / 8`, as
/// `SETBIT` numbers them.
///
/// The whole payload is read and checked before the bytes are made: its
/// counts against what is there, keys and values in order, a bit container's
/// count against its bits, nothing after the end, and no bit at or past
/// `byte_len * 8`.
pub(super) fn bitmap_bytes(byte_len: usize, blob: &[u8]) -> io::Result<Vec<u8>> {
    let mut c = Cursor { bytes: blob, at: 0 };
    let buckets = c.u64()?;
    let mut containers: Vec<(u64, Container)> = Vec::new();
    let mut last_high: Option<u32> = None;
    // The highest bit set.
    let mut top: Option<u64> = None;
    // Each turn reads at least eight bytes: the count ends with the payload.
    for _ in 0..buckets {
        let high = c.u32()?;
        if last_high.is_some_and(|h| high <= h) {
            return Err(rdb_invalid("a bitmap's buckets are out of order"));
        }
        last_high = Some(high);
        let cookie = c.u32()?;
        let (count, runs) = if cookie & 0xFFFF == COOKIE_RUNS {
            let count = (cookie >> 16) as usize + 1;
            (count, Some(c.take(count.div_ceil(8))?))
        } else if cookie == COOKIE_NO_RUNS {
            (c.u32()? as usize, None)
        } else {
            return Err(rdb_invalid("a bitmap that is not in roaring format"));
        };
        if count > 1 << 16 {
            return Err(rdb_invalid(
                "a bitmap bucket with more than 2^16 containers",
            ));
        }
        let header = c.take(count * 4)?;
        if runs.is_none() || count >= OFFSETS_FROM {
            // Where each container starts: they follow one another anyway.
            c.take(count * 4)?;
        }
        let mut last_key: Option<u16> = None;
        for (i, entry) in header.as_chunks::<4>().0.iter().enumerate() {
            let key = u16::from_le_bytes([entry[0], entry[1]]);
            let cardinality = usize::from(u16::from_le_bytes([entry[2], entry[3]])) + 1;
            if last_key.is_some_and(|k| key <= k) {
                return Err(rdb_invalid("a bitmap's containers are out of order"));
            }
            last_key = Some(key);
            let base = (u64::from(high) << 32) | (u64::from(key) << 16);
            let is_runs = runs.is_some_and(|flags| flags[i / 8] & (1 << (i % 8)) != 0);
            let (container, last) = if is_runs {
                let n = usize::from(c.u16()?);
                let body = c.take(n * 4)?;
                let mut end: Option<u32> = None;
                for run in body.as_chunks::<4>().0 {
                    let start = u32::from(u16::from_le_bytes([run[0], run[1]]));
                    let stop = start + u32::from(u16::from_le_bytes([run[2], run[3]]));
                    if stop > 0xFFFF || end.is_some_and(|e| start <= e) {
                        return Err(rdb_invalid("a bitmap's runs overlap or are out of order"));
                    }
                    end = Some(stop);
                }
                (Container::Runs(body), end)
            } else if cardinality <= VALUES_MAX {
                let body = c.take(cardinality * 2)?;
                let mut prev: Option<u16> = None;
                for v in body.as_chunks::<2>().0 {
                    let v = u16::from_le_bytes([v[0], v[1]]);
                    if prev.is_some_and(|p| v <= p) {
                        return Err(rdb_invalid("a bitmap's values are out of order"));
                    }
                    prev = Some(v);
                }
                (Container::Values(body), prev.map(u32::from))
            } else {
                let body = c.take(BITS_BYTES)?;
                let ones: usize = body.iter().map(|b| b.count_ones() as usize).sum();
                if ones != cardinality {
                    return Err(rdb_invalid(
                        "a bitmap container's count does not match its bits",
                    ));
                }
                let last = body
                    .iter()
                    .rposition(|&b| b != 0)
                    .map(|j| (j * 8 + 7 - body[j].leading_zeros() as usize) as u32);
                (Container::Bits(body), last)
            };
            let Some(last) = last else {
                return Err(rdb_invalid("an empty bitmap container"));
            };
            // Keys ascend, so the last container read holds the highest bit.
            top = Some(base | u64::from(last));
            containers.push((base, container));
        }
    }
    if c.at != blob.len() {
        return Err(rdb_invalid("bytes after the end of a bitmap"));
    }
    if top.is_some_and(|top| top >> 3 >= byte_len as u64) {
        return Err(rdb_invalid("a bitmap has a bit set past its length"));
    }

    // Every bit set is below `byte_len * 8`: each index below is in bounds.
    let mut out = vec![0u8; byte_len];
    let set = |out: &mut [u8], bit: u64| out[(bit >> 3) as usize] |= 0x80 >> (bit & 7);
    for (base, container) in containers {
        match container {
            Container::Values(body) => {
                for v in body.as_chunks::<2>().0 {
                    set(&mut out, base | u64::from(u16::from_le_bytes([v[0], v[1]])));
                }
            }
            Container::Bits(body) => {
                // Value `8j + k` is bit `k` of byte `j`: reversed, byte `j`
                // is the eight bits as `SETBIT` numbers them.
                let at = (base >> 3) as usize;
                for (j, &b) in body.iter().enumerate() {
                    if b != 0 {
                        out[at + j] |= b.reverse_bits();
                    }
                }
            }
            Container::Runs(body) => {
                for run in body.as_chunks::<4>().0 {
                    let mut bit = base | u64::from(u16::from_le_bytes([run[0], run[1]]));
                    let last = bit + u64::from(u16::from_le_bytes([run[2], run[3]]));
                    while bit <= last && bit & 7 != 0 {
                        set(&mut out, bit);
                        bit += 1;
                    }
                    while bit + 7 <= last {
                        out[(bit >> 3) as usize] = 0xFF;
                        bit += 8;
                    }
                    while bit <= last {
                        set(&mut out, bit);
                        bit += 1;
                    }
                }
            }
        }
    }
    Ok(out)
}

/// The hash templates a file holds (opcode 0xF2), by the id its hashes name
/// them by.
pub(super) type Templates = HashMap<u64, Vec<Vec<u8>>>;

/// One template record: its id, the number of field names, the names.
pub(super) fn read_template(r: &mut impl Read, templates: &mut Templates) -> io::Result<()> {
    let id = rdb_read_plain_length(r)?;
    let count = rdb_read_plain_length(r)?;
    if count == 0 {
        return Err(rdb_invalid("a hash template with no fields"));
    }
    if templates.contains_key(&id) {
        return Err(rdb_invalid(format!("hash template {id} is listed twice")));
    }
    let mut names = Vec::with_capacity(hint(usize::try_from(count).unwrap_or(usize::MAX)));
    for _ in 0..count {
        names.push(rdb_read_string(r)?);
    }
    templates.insert(id, names);
    Ok(())
}

/// A hash of these names and values, in order. A name given twice is a
/// corrupt payload.
fn template_hash(names: &[Vec<u8>], values: &[Vec<u8>]) -> io::Result<KiviDBValue> {
    if names.len() != values.len() {
        return Err(rdb_invalid(
            "a hash in template form has a value count other than its field count",
        ));
    }
    let mut seen = HashSet::with_capacity(names.len());
    let mut fields = crate::types::HashFields::with_capacity(names.len());
    for (name, value) in names.iter().zip(values) {
        if !seen.insert(name.as_slice()) {
            return Err(rdb_invalid("duplicate hash fields"));
        }
        fields.insert_loaded(name, value)?;
    }
    Ok(KiviDBValue::Hash(crate::hash_fields::shared(fields)))
}

/// A listpack of a template's values: the template's id first, an integer,
/// then the values.
fn template_values(blob: &[u8]) -> io::Result<(u64, Vec<Vec<u8>>)> {
    let mut elements = lp_elements(blob)?;
    if elements.is_empty() {
        return Err(rdb_invalid("an empty hash template listpack"));
    }
    let id = std::str::from_utf8(&elements[0])
        .ok()
        .and_then(|id| id.parse::<u64>().ok())
        .ok_or_else(|| rdb_invalid("a hash template listpack without its template id"))?;
    elements.remove(0);
    Ok((id, elements))
}

/// Types 30 and 32, in a file or a full sync: a hash that names one of the
/// file's templates. 30: one listpack, the template's id, then the values;
/// 32: the id, then one string per field.
pub(super) fn read_template_hash_ref(
    r: &mut impl Read,
    type_id: u8,
    templates: &Templates,
) -> io::Result<KiviDBValue> {
    let named = |id: u64| {
        templates.get(&id).ok_or_else(|| {
            rdb_invalid(format!(
                "a hash names template {id}, which the file does not hold"
            ))
        })
    };
    if type_id == 30 {
        let (id, values) = template_values(&rdb_read_string(r)?)?;
        return template_hash(named(id)?, &values);
    }
    let names = named(rdb_read_plain_length(r)?)?;
    let mut values = Vec::with_capacity(names.len());
    for _ in 0..names.len() {
        values.push(rdb_read_string(r)?);
    }
    template_hash(names, &values)
}

/// Types 29 and 31, as a `DUMP` payload holds them (and `RESTORE` carries
/// a hash `HIMPORT` made to a replica): the field names, as one listpack
/// (0) or a count and that many strings (1), then the values: one listpack
/// whose first element is the template's id (29), or one string per field
/// (31).
pub(super) fn read_template_hash(r: &mut impl Read, type_id: u8) -> io::Result<KiviDBValue> {
    let names = match rdb_read_plain_length(r)? {
        0 => lp_elements(&rdb_read_string(r)?)?,
        1 => {
            let count = rdb_read_plain_length(r)?;
            let mut names = Vec::with_capacity(hint(usize::try_from(count).unwrap_or(usize::MAX)));
            for _ in 0..count {
                names.push(rdb_read_string(r)?);
            }
            names
        }
        other => {
            return Err(rdb_invalid(format!(
                "unknown hash template field format {other}"
            )));
        }
    };
    if names.is_empty() {
        return Err(rdb_invalid("a hash template with no fields"));
    }
    let values = if type_id == 29 {
        template_values(&rdb_read_string(r)?)?.1
    } else {
        let mut values = Vec::with_capacity(names.len());
        for _ in 0..names.len() {
            values.push(rdb_read_string(r)?);
        }
        values
    };
    template_hash(&names, &values)
}

/// How an array element's value is kept (`AR_RDB_TAG_*`).
const AR_TAG_BYTES: u64 = 0;
const AR_TAG_INT: u64 = 1;
const AR_TAG_FLOAT: u64 = 2;
const AR_TAG_SHORT: u64 = 3;

/// RDB type 28, an array: the element count (never 0); 0, or 1 and the
/// index the last `ARINSERT` or `ARRING` wrote to; then each element, by
/// index: its index, a tag and its value (a string; an 8-byte little-endian
/// integer; an 8-byte little-endian double; a string of up to 7 bytes).
/// Numbers read back as the text Redis answers for them.
pub(super) fn read_array(r: &mut impl Read) -> io::Result<KiviDBValue> {
    let count = rdb_read_plain_length(r)?;
    if count == 0 {
        return Err(rdb_invalid("an empty array"));
    }
    let next_insert = match rdb_read_plain_length(r)? {
        0 => 0,
        1 => rdb_read_plain_length(r)?
            .checked_add(1)
            .ok_or_else(|| rdb_invalid("an array insert position out of range"))?,
        _ => {
            return Err(rdb_invalid(
                "an array insert position flag other than 0 or 1",
            ));
        }
    };
    let mut array = crate::types::ArrayInner::new();
    for _ in 0..count {
        let index = match rdb_read_length(r)? {
            (index, false) if index <= crate::types::ARRAY_MAX_INDEX => index,
            _ => return Err(rdb_invalid("an array index out of range")),
        };
        let value: Vec<u8> = match rdb_read_plain_length(r)? {
            AR_TAG_BYTES | AR_TAG_SHORT => rdb_read_string(r)?,
            AR_TAG_INT => {
                let mut b = [0u8; 8];
                r.read_exact(&mut b)?;
                i64::from_le_bytes(b).to_string().into_bytes()
            }
            AR_TAG_FLOAT => {
                let mut b = [0u8; 8];
                r.read_exact(&mut b)?;
                array_float_text(f64::from_le_bytes(b)).into_bytes()
            }
            other => {
                return Err(rdb_invalid(format!("unknown array element tag {other}")));
            }
        };
        if !array.set(index, Arc::from(value)) {
            return Err(rdb_invalid("an array index listed twice"));
        }
    }
    array.next_insert = next_insert;
    Ok(KiviDBValue::Array(Arc::new(parking_lot::RwLock::new(
        array,
    ))))
}

/// A float array element as Redis answers it: the shortest text that reads
/// back as it (whole numbers below 2^63 as their digits), with `.0` after
/// a finite one that has no point or exponent. Redis keeps a value as a
/// float only when this is the text it was given.
fn array_float_text(d: f64) -> String {
    const TWO_63: f64 = 9_223_372_036_854_775_808.0;
    let mut text = if d.is_nan() {
        "nan".to_string()
    } else if d.is_finite() && d.fract() == 0.0 && d != 0.0 && (-TWO_63..TWO_63).contains(&d) {
        (d as i64).to_string()
    } else {
        crate::commands::helpers::format_score(d)
    };
    if d.is_finite() && !text.contains(['.', 'e', 'E']) {
        text.push_str(".0");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 64-bit roaring payload of one bucket, high bits 0, with no run
    /// containers: each container its key and values.
    fn values_payload(containers: &[(u16, &[u16])]) -> Vec<u8> {
        let mut out = 1u64.to_le_bytes().to_vec();
        out.extend(0u32.to_le_bytes());
        out.extend(COOKIE_NO_RUNS.to_le_bytes());
        out.extend((containers.len() as u32).to_le_bytes());
        for (key, values) in containers {
            out.extend(key.to_le_bytes());
            out.extend((values.len() as u16 - 1).to_le_bytes());
        }
        let mut offset = out.len() + containers.len() * 4;
        for (_, values) in containers {
            out.extend((offset as u32).to_le_bytes());
            offset += values.len() * 2;
        }
        for (_, values) in containers {
            for v in *values {
                out.extend(v.to_le_bytes());
            }
        }
        out
    }

    fn bits_of(bytes: &[u8]) -> Vec<u64> {
        (0..bytes.len() as u64 * 8)
            .filter(|&n| bytes[(n / 8) as usize] & (0x80 >> (n % 8)) != 0)
            .collect()
    }

    #[test]
    fn values_land_where_setbit_puts_them() {
        let out = bitmap_bytes(13, &values_payload(&[(0, &[7, 100])])).unwrap();
        assert_eq!(bits_of(&out), [7, 100]);
        assert_eq!(out[0], 0x01);
        assert_eq!(out[12], 0x08);
        // A second container, 2^16 bits on.
        let out = bitmap_bytes(8193, &values_payload(&[(0, &[0]), (1, &[3])])).unwrap();
        assert_eq!(bits_of(&out), [0, 65536 + 3]);
    }

    #[test]
    fn runs_and_bit_containers_read() {
        // Runs: cookie 12347 with one container, its run flag set, no
        // offset table (fewer than 4 containers).
        let mut p = 1u64.to_le_bytes().to_vec();
        p.extend(0u32.to_le_bytes());
        p.extend(COOKIE_RUNS.to_le_bytes());
        p.push(1);
        p.extend(0u16.to_le_bytes());
        p.extend(29u16.to_le_bytes());
        p.extend(2u16.to_le_bytes());
        for (start, len) in [(3u16, 9u16), (20, 9)] {
            p.extend(start.to_le_bytes());
            p.extend(len.to_le_bytes());
        }
        let out = bitmap_bytes(4, &p).unwrap();
        let want: Vec<u64> = (3..=12).chain(20..=29).collect();
        assert_eq!(bits_of(&out), want);

        // A bit container: every third value below 2^16.
        let mut words = vec![0u8; BITS_BYTES];
        let mut count = 0;
        for v in (0..65536usize).step_by(3) {
            words[v / 8] |= 1 << (v % 8);
            count += 1;
        }
        let mut p = 1u64.to_le_bytes().to_vec();
        p.extend(0u32.to_le_bytes());
        p.extend(COOKIE_NO_RUNS.to_le_bytes());
        p.extend(1u32.to_le_bytes());
        p.extend(0u16.to_le_bytes());
        p.extend((count as u16 - 1).to_le_bytes());
        p.extend(28u32.to_le_bytes());
        p.extend(&words);
        let out = bitmap_bytes(8192, &p).unwrap();
        let want: Vec<u64> = (0..65536u64).step_by(3).collect();
        assert_eq!(bits_of(&out), want);
    }

    #[test]
    fn an_empty_bitmap_keeps_its_length() {
        let out = bitmap_bytes(3, &0u64.to_le_bytes()).unwrap();
        assert_eq!(out, [0, 0, 0]);
        assert_eq!(bitmap_bytes(0, &0u64.to_le_bytes()).unwrap(), b"");
    }

    #[test]
    fn what_does_not_read_whole_is_refused_and_nothing_panics() {
        let good = values_payload(&[(0, &[7, 100]), (2, &[1, 2, 3])]);
        let len = (2 << 16) / 8 + 1;
        assert!(bitmap_bytes(len, &good).is_ok());
        // Cut anywhere.
        for cut in 0..good.len() {
            assert!(bitmap_bytes(len, &good[..cut]).is_err(), "cut at {cut}");
        }
        // Each byte altered: an error or a bitmap, never a panic.
        for at in 0..good.len() {
            for flip in [0x01u8, 0x80, 0xFF] {
                let mut bad = good.clone();
                bad[at] ^= flip;
                let _ = bitmap_bytes(len, &bad);
            }
        }
        // A bit past the length.
        assert!(bitmap_bytes(12, &values_payload(&[(0, &[100])])).is_err());
        // Something after the end.
        let mut longer = good.clone();
        longer.push(0);
        assert!(bitmap_bytes(len, &longer).is_err());
        // Values out of order, a key repeated.
        assert!(bitmap_bytes(13, &values_payload(&[(0, &[100, 7])])).is_err());
        assert!(bitmap_bytes(13, &values_payload(&[(0, &[1]), (0, &[2])])).is_err());
        // A count of buckets far past what is there.
        let mut many = u64::MAX.to_le_bytes().to_vec();
        many.extend(&good[8..]);
        assert!(bitmap_bytes(len, &many).is_err());
    }

    #[test]
    fn a_bitmap_longer_than_a_string_is_refused_before_it_is_read() {
        // Type 33, a length of 512 MiB + 1 in the 32-bit form, nothing else.
        let mut payload = vec![33, 0x80];
        payload.extend(((BITMAP_MAX_BYTES + 1) as u32).to_be_bytes());
        let why = refuse_payload(&payload).unwrap();
        assert!(why.contains("longer than the 512 MiB"), "{why}");
        let mut payload = vec![33, 0x80];
        payload.extend((BITMAP_MAX_BYTES as u32).to_be_bytes());
        assert_eq!(refuse_payload(&payload), None);
        let Err(err) = read_bitmap(&mut &payload[1..], Some("big")) else {
            panic!("a cut bitmap reads");
        };
        assert!(!err.to_string().contains("512 MiB"), "{err}");
    }

    #[test]
    fn array_floats_read_as_redis_answers_them() {
        assert_eq!(array_float_text(3.5), "3.5");
        assert_eq!(array_float_text(5.0), "5.0");
        assert_eq!(array_float_text(-0.0), "-0.0");
        assert_eq!(array_float_text(1e300), "1e+300");
        assert_eq!(array_float_text(0.1), "0.1");
    }
}
