//! Which snapshots a storage tier may hold at a start, and the mark of a save that has
//! not ended.
//!
//! A save that is installed removes the snapshots before it, and the values in them. So
//! a start goes ahead only if it knows of every snapshot with values why it is there:
//!
//! - it is the one the dump to be loaded names, or an older one of the same tier; or
//! - a save published it whose dump was never put in place. Such a save leaves its
//!   [`Mark`] in the data directory: the tier, and the newest snapshot there was
//!   before. What is later is of that save, or of one after it that did not end
//!   either.
//!
//! Any other is a dataset whose dump is not here: the data directory is not mounted, or
//! is another's, or the dump in it was put back from before. The start is refused then,
//! and nothing was removed or written.

use crate::tier::SegmentStore as _;
use crate::tier::Store;
use crate::tier::capture::{Captures as _, SnapshotId};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The file with the mark.
const PATH: &str = "dump.kdb.saving";
const MAGIC: &str = "kividb-saving-1";

/// The number of the snapshot that goes with the dump in place, 0 for none: no mark is
/// for one up to it.
static IN_PLACE: AtomicU64 = AtomicU64::new(0);

/// The snapshots of this tier after this one are of saves that did not end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mark(SnapshotId);

impl Mark {
    /// The one in the data directory. None that can be read is as none: what it was for
    /// is not known then.
    fn read() -> Option<Mark> {
        let text = std::fs::read_to_string(PATH).ok()?;
        let (body, sum) = text.trim_end().rsplit_once('\n')?;
        if sum != Self::sum(body) {
            return None;
        }
        let mut lines = body.lines();
        if lines.next()? != MAGIC {
            return None;
        }
        let tier = u128::from_str_radix(lines.next()?, 16).ok()?.to_be_bytes();
        let number = lines.next()?.parse().ok()?;
        Some(Mark(SnapshotId { tier, number }))
    }

    fn write(self) -> io::Result<()> {
        let tier = u128::from_be_bytes(self.0.tier);
        let body = format!("{MAGIC}\n{tier:032x}\n{}", self.0.number);
        let text = format!("{body}\n{}\n", Self::sum(&body));
        crate::aof::write_file_durably(PATH, text.as_bytes())
    }

    fn sum(body: &str) -> String {
        format!("{:016x}", xxhash_rust::xxh3::xxh3_64(body.as_bytes()))
    }
}

/// A save is about to publish a snapshot with values: once this has returned, a start
/// that finds it without its dump knows it for what it is. A mark that is there stays,
/// as the save that left it is not settled either.
pub(super) fn begins(tier: &Store) -> io::Result<()> {
    let newest = tier.published().last().map_or(0, |there| there.number);
    let in_place = IN_PLACE.load(Relaxed);
    let id = tier.tier_id();
    let before = Mark::read()
        .filter(|Mark(mark)| mark.tier == id && mark.number <= newest)
        .map_or(newest, |Mark(mark)| mark.number)
        .max(in_place);
    let mark = Mark(SnapshotId {
        tier: id,
        number: before,
    });
    if Mark::read() == Some(mark) {
        return Ok(());
    }
    mark.write()
}

/// The dump of `snapshot` is in place, and on disk: no save before it matters any more.
pub(super) fn ended(snapshot: SnapshotId) {
    IN_PLACE.store(snapshot.number, Relaxed);
    if let Err(e) = crate::aof::remove_durably(PATH) {
        // The next save, or start, has it say what is so.
        log_warn!("{PATH} could not be removed: {e}");
    }
}

/// What a start is from.
#[derive(Clone, Copy, Debug)]
pub enum From<'a> {
    /// The dump at this path, and the snapshot it names.
    Dump(&'a str, Option<SnapshotId>),
    /// There is no `dump.kdb`.
    Nothing,
    /// A file named by `preload-file`, and no dump.
    Preload,
}

/// Whether a start may go on with `tier`, which was opened from the snapshot that `from`
/// names, and is not bound yet: an error says what is there, and what to do.
pub(super) fn known(tier: &Store, dir: &Path, from: From<'_>) -> io::Result<()> {
    let named = match from {
        From::Dump(_, named) => named.map(|named| named.number),
        From::Nothing | From::Preload => None,
    };
    let mark = Mark::read().filter(|Mark(mark)| mark.tier == tier.tier_id());
    let explained = |number: u64| match from {
        From::Preload => false,
        _ => {
            named.is_some_and(|named| number <= named)
                || mark.is_some_and(|Mark(before)| number > before.number)
        }
    };
    let there = tier.published();
    let with_values = there.iter().filter(|there| there.values);
    let unknown: Vec<String> = with_values
        .filter(|there| !explained(there.number))
        .map(|there| there.number.to_string())
        .collect();
    if unknown.is_empty() {
        // With a dump, later ones are of saves that did not end, and nothing else is.
        if let Some(number) = named {
            IN_PLACE.store(number, Relaxed);
            let tier = tier.tier_id();
            if there
                .iter()
                .any(|there| there.values && there.number > number)
            {
                let mark = Mark(SnapshotId { tier, number });
                if Mark::read() != Some(mark) {
                    mark.write()?;
                }
            } else {
                crate::aof::remove_durably(PATH)?;
            }
        }
        return Ok(());
    }
    let dir = dir.display();
    let (found, goes_on) = match from {
        From::Dump(path, None) => (
            format!("{path} names no snapshot of the storage tier"),
            "Is the data directory the right one, and its dump.kdb the one that was last saved \
             there? Put that back and start again",
        ),
        From::Dump(path, Some(named)) => (
            format!("{path} names snapshot {} of the storage tier", named.number),
            "Is its dump.kdb the one that was last saved there? Put that back and start again",
        ),
        From::Nothing => (
            "there is no dump.kdb in the data directory".to_string(),
            "Is the data directory the right one, and mounted? Put dump.kdb and the append-only \
             files back and start again",
        ),
        From::Preload => (
            "preload-file loads another dataset".to_string(),
            "Give it an empty directory for its tier",
        ),
    };
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        Unknown(format!(
            "{found}, and '{dir}' holds the values of a dataset that it does not go with \
             (snapshot {}, {} bytes in all). Started so, the server would remove them at its \
             next save. {goes_on}; or, to start without that dataset, move '{dir}' away first. \
             Nothing was changed",
            unknown.join(", "),
            tier.stats().disk_bytes,
        )),
    ))
}

/// Why a start is refused ([`known`]).
#[derive(Debug)]
struct Unknown(String);

impl std::fmt::Display for Unknown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unknown {}

/// Whether `e` says so: what is on disk is whole, and it is the start that is refused.
pub fn is_refusal(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<Unknown>())
}

/// Whether the tier holds values for a snapshot other than the one that goes with the
/// dump in place: of saves that did not end, or of one before.
pub(super) fn leftovers(tier: &Store) -> bool {
    let in_place = IN_PLACE.load(Relaxed);
    let there = tier.published();
    there
        .iter()
        .any(|there| there.values && there.number != in_place)
}
