//! Whose RDB a file, a full-sync payload or a `DUMP` payload is.
//!
//! Redis and Valkey share the RDB format up to RDB 11 (Redis 7.2, Valkey 7.2
//! and 8). Past it they part: Redis went on to RDB 12 and later, and Valkey
//! 9.0 jumped to RDB 80, with a `VALKEY` header in place of `REDIS` and
//! numbers of its own for what it added. The same type byte can mean more
//! than one thing: 22 is Valkey's hash with field TTLs, a Redis 7.4
//! pre-release encoding under RDB 12, and, under RDB 11 or older, Dragonfly's
//! hash with field TTLs, in Valkey's encoding (`rdb_extensions`). So the
//! reader is told whose file it reads, by the header (a
//! file, a full sync) or by the version in the trailer (a `DUMP` payload,
//! which has no header).
//!
//! Whatever this does not know is refused by name, never skipped: a load
//! that drops part of the data and reports success is the one thing a
//! migration must not do.

use super::{
    hint, rdb_invalid, rdb_read_millisecond_time, rdb_read_plain_length, rdb_read_string,
    rdb_read_value,
};
use crate::types::KiviDBValue;
use std::io::{self, Read};

/// The RDB version Valkey 9.0 and 9.1 write (`RDB_VERSION` in Valkey's
/// `rdb.h`). Valkey 9.2 writes 81, with a type this does not read yet.
pub(super) const VALKEY_RDB_VERSION: u16 = 80;

/// The newest Redis RDB version read: the one Redis 8.12 writes. What
/// 8.12 added to the format is read where it is an encoding of a type KiviDB
/// has, and refused by name where it is not ([`refuse_redis_type`]).
/// Only what is read is capped by it: nothing KiviDB writes carries it.
pub(super) const REDIS_RDB_VERSION_MAX: u16 = 17;

/// Whose numbering an RDB's type bytes and opcodes follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialect {
    /// Redis, and everything that writes Redis's format (Valkey up to 8).
    Redis,
    /// Valkey 9 (RDB 80).
    Valkey,
}

/// The dialect a file's 9-byte header names: `REDIS` and four digits, or
/// `VALKEY` and three. A Valkey version other than the one this reads is
/// refused, as Valkey refuses one newer than its own.
pub(super) fn from_header(header: &[u8; 9]) -> io::Result<Dialect> {
    if header.starts_with(b"REDIS") {
        return Ok(Dialect::Redis);
    }
    let Some(digits) = header.strip_prefix(b"VALKEY") else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a Redis or Valkey RDB file",
        ));
    };
    let version: u16 = std::str::from_utf8(digits)
        .ok()
        .and_then(|digits| digits.parse().ok())
        .ok_or_else(|| rdb_invalid("a VALKEY header without an RDB version"))?;
    match version {
        VALKEY_RDB_VERSION => Ok(Dialect::Valkey),
        newer if newer > VALKEY_RDB_VERSION => {
            Err(super::rdb_extensions::unrepresentable(format!(
                "Valkey RDB version {newer} is newer than the one this server reads \
             ({VALKEY_RDB_VERSION}, Valkey 9.0 and 9.1)"
            )))
        }
        // Valkey itself never writes a VALKEY header below 80.
        older => Err(rdb_invalid(format!(
            "a VALKEY header with RDB version {older}, which Valkey does not write"
        ))),
    }
}

/// Whether `prefix`, the first bytes of a file, is the header of an RDB
/// this reads: Redis's or Valkey's.
pub fn is_rdb_header(prefix: &[u8]) -> bool {
    prefix.starts_with(b"REDIS") || prefix.starts_with(b"VALKEY")
}

/// The dialect of a `DUMP` payload, by the RDB version in its trailer:
/// Redis's up to 8.12's, or Valkey 9's. `None` for any other: Redis
/// releases newer than this knows, and Valkey's newer RDB versions, are
/// refused, as each refuses a payload from a newer version than its own.
pub(super) fn of_dump_version(version: u16) -> Option<Dialect> {
    match version {
        0..=REDIS_RDB_VERSION_MAX => Some(Dialect::Redis),
        VALKEY_RDB_VERSION => Some(Dialect::Valkey),
        _ => None,
    }
}

/// The refusal of a Redis 8.12 type KiviDB does not hold, by what it is:
/// a roaring bitmap (`TYPE` `bitmap`, RDB type 33), and a set in the
/// encodings 8.12 keeps for one whose members have their own TTLs
/// (`SPEXPIRE`; 34 the small one, 35 the large). Such a set keeps that
/// encoding after `SPERSIST`, so it is refused whatever its members' TTLs
/// are now: loaded without them, members Redis is going to delete would be
/// kept. `None` for any other type byte. `key` names it, when known.
pub(super) fn refuse_redis_type(type_id: u8, key: Option<&str>) -> Option<String> {
    let named = key.map(|k| format!(" {k}")).unwrap_or_default();
    match type_id {
        33 => Some(format!(
            "the key{named} is a Redis 8.12 roaring bitmap (TYPE bitmap, RDB type 33), \
             which KiviDB does not have"
        )),
        34 | 35 => Some(format!(
            "the set{named} is in the encoding Redis 8.12 keeps for sets whose members have \
             their own TTLs (SPEXPIRE, RDB type {type_id}): KiviDB keeps no TTLs for set \
             members, and loading it without them would keep members Redis is going to delete"
        )),
        _ => None,
    }
}

/// A key's value in the given dialect, its type byte already read. `None`
/// for a key that holds nothing any more (a hash all of whose fields are
/// past their TTL), which Valkey skips too.
pub(super) fn read_value(
    r: &mut impl Read,
    type_id: u8,
    dialect: Dialect,
) -> io::Result<Option<KiviDBValue>> {
    match dialect {
        Dialect::Redis => rdb_read_value(r, type_id),
        Dialect::Valkey => match type_id {
            // RDB_TYPE_HASH_2: a hash whose fields may have TTLs.
            22 => read_valkey_hash_2(r),
            // The types Valkey shares with Redis: up to RDB 11's.
            0..=21 => rdb_read_value(r, type_id),
            other => Err(super::rdb_extensions::unrepresentable(format!(
                "RDB type {other} is not one Valkey 9.0 or 9.1 writes"
            ))),
        },
    }
}

/// Valkey's `RDB_OPCODE_SLOT_IMPORT` (243), read so that the refusal can say
/// what it was: a slot migration into this node, in progress when the file
/// was saved. The keys of those slots it holds are part of what was being
/// moved, not the whole of it, so the file is refused rather than loaded
/// with them, or without them.
pub(super) fn refuse_slot_import(r: &mut impl Read) -> io::Error {
    let what = describe_slot_import(r).unwrap_or_default();
    super::rdb_extensions::unrepresentable(format!(
        "the file holds a Valkey slot migration into this node that was in progress \
         when it was saved{what}: the keys of those slots are not all there. Finish or \
         cancel the migration on the Valkey node, then save the file again"
    ))
}

/// The job's name and its slot ranges, as the refusal names them.
fn describe_slot_import(r: &mut impl Read) -> io::Result<String> {
    let job = String::from_utf8_lossy(&rdb_read_string(r)?).into_owned();
    let count = rdb_read_plain_length(r)?;
    let mut ranges = Vec::new();
    for _ in 0..count.min(16) {
        let start = rdb_read_plain_length(r)?;
        let end = rdb_read_plain_length(r)?;
        ranges.push(format!("{start}-{end}"));
    }
    if count > 16 {
        ranges.push("...".into());
    }
    Ok(format!(" (job {job}, slots {})", ranges.join(" ")))
}

/// When a hash field of a Redis, Valkey, Dragonfly or KeyDB file or `DUMP`
/// payload whose expiry is `at_ms` (Unix milliseconds) expires, on the clock
/// field TTLs are kept by. One further out than the clock can hold is a
/// corrupt file.
///
/// A time that has come is kept as the moment it was, and the field with it:
/// `field_expiry` removes it, and a master sends its `HDEL` (#415). Dropped
/// here by the clock of each reader, a field a master kept was gone on a
/// replica that read the same full sync or `RESTORE` a moment later, and a
/// write the master made to the field while it lived (`HINCRBY`,
/// `HPERSIST`) came out differently there.
///
/// Kept as the file holds it, Unix milliseconds, so that `HPEXPIRETIME`
/// reads back the very millisecond the file holds (#594).
pub(super) fn field_deadline(at_ms: u64) -> crate::types::FieldDeadline {
    at_ms
}

/// Valkey 9's `RDB_TYPE_HASH_2`: a count, then each field's name, its value
/// and its expiry, an 8-byte little-endian Unix time in milliseconds, or -1
/// for none. Fields already past their time are kept with it (see
/// [`field_deadline`]).
fn read_valkey_hash_2(r: &mut impl Read) -> io::Result<Option<KiviDBValue>> {
    let count = rdb_read_plain_length(r)?;
    let mut fields: Vec<(Vec<u8>, Vec<u8>, Option<u64>)> =
        Vec::with_capacity(hint(usize::try_from(count).unwrap_or(usize::MAX)));
    for _ in 0..count {
        let field = rdb_read_string(r)?;
        let value = rdb_read_string(r)?;
        let expires_at = match rdb_read_millisecond_time(r)? {
            -1 => None,
            at => Some(u64::try_from(at).map_err(|_| rdb_invalid("bad hash field expiry"))?),
        };
        fields.push((field, value, expires_at));
    }

    let mut inner =
        crate::types::HashInner::from_fields(crate::types::HashFields::with_capacity(fields.len()));
    // One named twice is a corrupt file.
    let mut names = std::collections::HashSet::with_capacity(fields.len());
    for (field, value, expires_at) in fields {
        if !names.insert(field.clone()) {
            return Err(rdb_invalid("duplicate hash fields"));
        }
        if let Some(at) = expires_at {
            inner.expiries.insert(&field, field_deadline(at));
        }
        inner.fields.insert_loaded(&field, &value)?;
    }
    // Nothing there: no key, as Valkey loads none.
    if inner.fields.is_empty() {
        return Ok(None);
    }
    if inner.expiries.is_empty() {
        // No field has a TTL left: a plain hash, as Valkey writes one
        // that never had any.
        return Ok(Some(KiviDBValue::Hash(crate::hash_fields::shared(
            inner.fields,
        ))));
    }
    Ok(Some(KiviDBValue::HashEx(crate::hash_fields::shared_ex(
        inner,
    ))))
}
