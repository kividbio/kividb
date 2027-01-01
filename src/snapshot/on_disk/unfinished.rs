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
//! The mark says which temporary file is to become the dump, before it does. That file is
//! there until it is the dump, in one step: so a start knows from the mark alone whether
//! a save got as far, also if the dump is gone since and the mark was not removed.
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

/// The snapshots of `tier` after the one numbered `before` are of saves that did not end.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Mark {
    tier: [u8; 16],
    before: u64,
    /// The snapshot whose dump is being put in place, and the name that has until then:
    /// once that is gone, no snapshot up to this one is of such a save.
    installing: Option<(u64, String)>,
}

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
        let before = lines.next()?.parse().ok()?;
        let installing = match lines.next() {
            Some(number) => Some((number.parse().ok()?, lines.next()?.to_string())),
            None => None,
        };
        Some(Mark {
            tier,
            before,
            installing,
        })
    }

    /// What it says now: no dump is being put in place.
    fn settled(self) -> Mark {
        let before = match &self.installing {
            Some((number, name)) if !Path::new(name).exists() => *number,
            _ => self.before,
        };
        Mark {
            before,
            installing: None,
            ..self
        }
    }

    fn write(&self) -> io::Result<()> {
        let tier = u128::from_be_bytes(self.tier);
        let mut body = format!("{MAGIC}\n{tier:032x}\n{}", self.before);
        if let Some((number, name)) = &self.installing {
            body += &format!("\n{number}\n{name}");
        }
        let text = format!("{body}\n{}\n", Self::sum(&body));
        crate::aof::write_file_durably(PATH, text.as_bytes())
    }

    fn sum(body: &str) -> String {
        format!("{:016x}", xxhash_rust::xxh3::xxh3_64(body.as_bytes()))
    }

    /// Have the file say this, on disk.
    fn keep(&self) -> io::Result<()> {
        if Mark::read().as_ref() == Some(self) {
            // It may be there without being on disk, after a sync that failed.
            return crate::aof::sync_dir();
        }
        self.write()
    }
}

/// A save is about to publish a snapshot, with `values` or not: once this has returned,
/// a start that finds it without its dump knows it for what it is. A mark that is there
/// stays, as the save that left it is not settled either.
pub(super) fn begins(tier: &Store, values: bool) -> io::Result<()> {
    let newest = tier.published().last().map_or(0, |there| there.number);
    let id = tier.tier_id();
    let mark = Mark::read()
        .filter(|mark| mark.tier == id)
        .map(Mark::settled)
        .filter(|mark| mark.before <= newest);
    if mark.is_none() && !values {
        return Ok(());
    }
    let before = mark.map_or(newest, |mark| mark.before);
    Mark {
        tier: id,
        before: before.max(IN_PLACE.load(Relaxed)),
        installing: None,
    }
    .keep()
}

/// The dump of `snapshot` is written and synced as `name`, and is to be put in its place
/// next.
pub fn installs(snapshot: SnapshotId, name: &str) -> io::Result<()> {
    match Mark::read() {
        Some(mark) if mark.tier == snapshot.tier => Mark {
            installing: Some((snapshot.number, name.to_string())),
            ..mark
        }
        .write(),
        _ => Ok(()),
    }
}

/// Before the temporary files of dumps are removed: whether they may be.
pub fn settles() -> bool {
    match Mark::read() {
        Some(mark) if mark.installing.is_some() => match mark.settled().write() {
            Ok(()) => true,
            Err(e) => {
                log_warn!(
                    "{PATH} could not be written: {e}: the dumps of saves that did not end stay"
                );
                false
            }
        },
        _ => true,
    }
}

/// The dump of `snapshot` is in place, and on disk: no save before it matters any more.
pub(super) fn ended(snapshot: SnapshotId) {
    IN_PLACE.store(snapshot.number, Relaxed);
    let removed = match crate::aof::injected_failure("mark-stays") {
        true => Err(io::Error::other("it was to stay")),
        false => crate::aof::remove_durably(PATH),
    };
    if let Err(e) = removed {
        // It says the same as none would.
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
    let mark = Mark::read().filter(|mark| mark.tier == tier.tier_id());
    let mark = mark.map(Mark::settled);
    let explained = |number: u64| match from {
        From::Preload => false,
        _ => {
            named.is_some_and(|named| number <= named)
                || mark.as_ref().is_some_and(|mark| number > mark.before)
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
                Mark {
                    tier,
                    before: number,
                    installing: None,
                }
                .keep()?;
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
