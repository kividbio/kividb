//! A tier's directory: the lock that keeps other processes out, the identity
//! file, the numbers of its segments and snapshots, and the directories of
//! those.
//!
//! The rules are in `docs/design/tiered-storage-disk-architecture.md` (2, 8.2
//! and 10.4). No crash brings a segment's number back, as long as the disk keeps
//! what it said it had synced. The identity file holds a limit, and a number
//! is given out only while it is below one that is already durable. A start
//! numbers from the limit it finds, so it passes over every number an earlier
//! run may have used.

use super::format::{Manifest, SEGMENT_HEADER_LEN, SegmentHeader, field, invalid};
use super::sync::assert_unlocked;
use parking_lot::Mutex;
use rand::RngCore;
use rustix::fs::{
    AtFlags, Dir, FileType, Mode, OFlags, fstatvfs, linkat, mkdirat, openat, renameat, statat,
    unlinkat,
};
use rustix::io::{Errno, retry_on_intr};
use std::fs::{File, TryLockError};
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

const IDENTITY: &str = "identity";
const IDENTITY_TEMP: &str = "identity.tmp";
const MANIFEST: &str = "manifest";
const IDENTITY_LEN: usize = 40;
const IDENTITY_VERSION: u32 = 1;
/// How far the limit is raised at a time. A restart skips at most as many.
const NUMBERS_AT_ONCE: u64 = 1024;

/// A tier's directory. No other process opens it while this is held.
pub struct TierDir {
    dir: Locked,
    tier_id: [u8; 16],
    seed: u64,
    numbers: Mutex<Numbers>,
}

struct Numbers {
    next: u64,
    /// Durable: a limit that may not be is never put here.
    limit: u64,
}

impl TierDir {
    /// Makes a tier in a directory that exists and holds none. Whoever made
    /// the directory has synced the one it is in, and lets no other user into
    /// it: one who can open it can take its lock. `AlreadyExists` when
    /// there is an identity file, damaged or not: nothing here replaces one.
    /// After any other error, a start may find the new tier or none.
    pub fn create(path: &Path) -> io::Result<Self> {
        let dir = Locked::new(path)?;
        let found = Contents::of(&dir)?;
        if found.identity {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "the directory holds a tier already",
            ));
        }
        if found.last_number.is_some() {
            return Err(invalid(NO_IDENTITY));
        }
        let mut random = [0; 24];
        rand::rngs::OsRng.try_fill_bytes(&mut random)?;
        let mut tier_id: [u8; 16] = field(&random, 0);
        // The marks of a random UUID (version 4).
        tier_id[6] = tier_id[6] & 0x0f | 0x40;
        tier_id[8] = tier_id[8] & 0x3f | 0x80;
        let identity = Identity {
            tier_id,
            seed: u64::from_le_bytes(field(&random, 16)),
            limit: 0,
        };
        let tier = TierDir::new(dir, &identity);
        tier.publish(identity.limit)?;
        Ok(tier)
    }

    /// Whether the directory has an identity file, damaged or not.
    pub fn is_in(path: &Path) -> io::Result<bool> {
        path.join(IDENTITY).try_exists()
    }

    /// Opens a tier that has held nothing yet, and changes nothing there.
    /// `NotFound` when the directory holds none, `WouldBlock` while another has it
    /// open. `Unsupported` when it holds more than its identity: that is for
    /// [`TierDir::recover`].
    pub fn open(path: &Path) -> io::Result<Self> {
        let (tier, found) = TierDir::recover(path)?;
        if found.last_number.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the tier holds segments, and has to be recovered",
            ));
        }
        Ok(tier)
    }

    /// Opens a tier with what it holds, and changes nothing there. `NotFound` and
    /// `WouldBlock` as [`TierDir::open`]. `InvalidData` when there is a name that
    /// is not the tier's, or a number that was never given out.
    pub(super) fn recover(path: &Path) -> io::Result<(Self, Contents)> {
        let dir = Locked::new(path)?;
        let found = Contents::of(&dir)?;
        if !found.identity {
            return Err(match found.last_number {
                Some(_) => invalid(NO_IDENTITY),
                None => io::Error::new(io::ErrorKind::NotFound, "the directory holds no tier"),
            });
        }
        let identity = Identity::read(&dir)?;
        if let Some(number) = found.last_number.filter(|&number| number >= identity.limit) {
            return Err(invalid(format!(
                "the number {number} of a file in the tier's directory is not below the \
                 identity file's limit of {}",
                identity.limit
            )));
        }
        Ok((TierDir::new(dir, &identity), found))
    }

    /// Numbers from the limit: the ones below it may have been used.
    fn new(dir: Locked, identity: &Identity) -> Self {
        TierDir {
            dir,
            tier_id: identity.tier_id,
            seed: identity.seed,
            numbers: Mutex::new(Numbers {
                next: identity.limit,
                limit: identity.limit,
            }),
        }
    }

    pub fn tier_id(&self) -> [u8; 16] {
        self.tier_id
    }

    /// The seed of the hashes of keys in records.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Makes the file of a new segment, under a number that no other segment
    /// of this tier has had: its header, and zeros up to the end of `region`.
    ///
    /// The file is there after a power cut once this returns: its header is
    /// synced before it gets its name, and its name before this returns. No
    /// record in it can count as synced earlier. After an error there is no
    /// segment, its number is not used again, and its file is gone, or named in
    /// the error. A panic once the file is there is such an error too.
    ///
    /// Waits for the disk, so the caller holds no shard, table, chunk or slot
    /// lock. One segment is made at a time, and the limit is raised under the
    /// same lock: a failed sync of the directory is reported once, and must
    /// not be taken for another's.
    pub fn create_segment(
        &self,
        region: u32,
        align: u32,
    ) -> Result<(SegmentHeader, File), NotMade> {
        assert_unlocked();
        let mut numbers = self.numbers.lock();
        let header = SegmentHeader {
            region,
            align,
            number: self.next_number(&mut numbers)?,
            tier_id: self.tier_id,
        };
        let mut bytes = header.encode()?.to_vec();
        bytes.resize(region as usize, 0);
        let (name, temp) = segment_names(header.number);
        let new = OFlags::RDWR | OFlags::CREATE | OFlags::EXCL;
        let mut file = step("segment create", || self.dir.open(&temp, new))?;
        let made = catch_unwind(AssertUnwindSafe(|| {
            let dir = &self.dir.0;
            step("segment write", || file.write_all(&bytes))?;
            step("segment sync", || file.sync_all())?;
            step("segment rename", || Ok(renameat(dir, &temp, dir, &name)?))?;
            step("segment sync dir", || dir.sync_all())
        }))
        .unwrap_or_else(|_| Err(io::Error::other("a panic while a segment was made")));
        if let Err(cause) = made {
            let kept = self.unlink_segment(header.number).is_err();
            return Err(NotMade {
                cause,
                leftover: kept.then_some(header),
            });
        }
        Ok((header, file))
    }

    /// Makes a new segment in the file of one that is gone, `old`, under a number that
    /// no other has had. Nobody else has the file, and no other link to it is left.
    ///
    /// The steps are those of [`TierDir::create_segment`], and it is there as surely
    /// once this returns. Its old name goes first: a file with a segment's name has
    /// that one's header. What is after the header stays. Records of the segment
    /// before are no record of this one: their checksums have its number in them.
    ///
    /// After an error the file is gone, or counts for both numbers.
    pub fn reuse_segment(
        &self,
        old: u64,
        file: &File,
        region: u32,
        align: u32,
    ) -> Result<SegmentHeader, NotMade> {
        assert_unlocked();
        let mut numbers = self.numbers.lock();
        let mut header = SegmentHeader {
            region,
            align,
            number: old,
            tier_id: self.tier_id,
        };
        let made = catch_unwind(AssertUnwindSafe(|| {
            header.number = self.next_number(&mut numbers)?;
            let mut bytes = header.encode()?.to_vec();
            bytes.resize(region as usize, 0);
            let ((before, _), (name, temp)) = (segment_names(old), segment_names(header.number));
            let dir = &self.dir.0;
            step("reuse take", || Ok(renameat(dir, &before, dir, &temp)?))?;
            step("reuse write", || file.write_all_at(&bytes, 0))?;
            step("reuse sync", || file.sync_data())?;
            step("reuse rename", || Ok(renameat(dir, &temp, dir, &name)?))?;
            step("reuse sync dir", || dir.sync_all())
        }))
        .unwrap_or_else(|_| Err(io::Error::other("a panic while a segment was made")));
        let Err(cause) = made else {
            return Ok(header);
        };
        let gone = [old, header.number].map(|number| self.unlink_segment(number).is_ok());
        Err(NotMade {
            cause,
            leftover: (gone != [true; 2]).then_some(header),
        })
    }

    /// Takes a segment's name away, or the one it had while it was made. Its
    /// bytes go once nothing has it open and no other link is left. A power cut
    /// may bring the name back.
    ///
    /// A panic is an error too, so that the file goes on counting.
    pub fn unlink_segment(&self, number: u64) -> io::Result<()> {
        assert_unlocked();
        let (name, temp) = segment_names(number);
        catch_unwind(AssertUnwindSafe(|| {
            step("segment unlink", || {
                self.unlink(&temp)?;
                self.unlink(&name)
            })
        }))
        .unwrap_or_else(|_| Err(io::Error::other("a panic while a segment was unlinked")))
    }

    /// A name that is gone already is no error.
    fn unlink(&self, name: &str) -> io::Result<()> {
        gone(unlinkat(&self.dir.0, name, AtFlags::empty()))
    }

    /// Makes the directory of a capture, under a name that a start removes.
    pub fn create_capture(&self) -> io::Result<CaptureDir> {
        assert_unlocked();
        let number = self.next_number(&mut self.numbers.lock())?;
        let (_, temp) = snapshot_names(number);
        step("capture create", || {
            Ok(mkdirat(&self.dir.0, &temp, Mode::from_raw_mode(0o700))?)
        })?;
        match step("capture open", || self.dir.open(&temp, DIRECTORY)) {
            Ok(dir) => Ok(CaptureDir { number, dir }),
            Err(e) => {
                let _ = unlinkat(&self.dir.0, &temp, AtFlags::REMOVEDIR);
                Err(e)
            }
        }
    }

    /// Links a segment's file into a capture's directory. The segment has its
    /// name here for as long as this takes.
    pub fn link_segment(&self, capture: &CaptureDir, number: u64) -> io::Result<()> {
        assert_unlocked();
        let (name, _) = segment_names(number);
        step("capture link", || {
            Ok(linkat(
                &self.dir.0,
                &name,
                &capture.dir,
                &name,
                AtFlags::empty(),
            )?)
        })
    }

    /// Makes a capture's directory a snapshot's, durably: its manifest, with the
    /// segments it links and their ends, the sync of its links, its name, and the
    /// sync of that. Gives the snapshot's number, which is higher than that of any
    /// published before: one is published at a time.
    ///
    /// `named` is called with the number once the directory has its name, or may
    /// have it. An error after that leaves it to the disk which name a start finds.
    pub fn publish_capture(
        &self,
        capture: &CaptureDir,
        last_id: u32,
        segments: Vec<(u64, u32)>,
        named: impl FnOnce(u64),
    ) -> io::Result<u64> {
        assert_unlocked();
        let number = self.next_number(&mut self.numbers.lock())?;
        let manifest = Manifest {
            tier_id: self.tier_id,
            seed: self.seed,
            number,
            last_id,
            segments,
        }
        .encode()?;
        let new = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL;
        let mut file = step("manifest create", || open_at(&capture.dir, MANIFEST, new))?;
        step("manifest write", || file.write_all(&manifest))?;
        step("manifest sync", || file.sync_all())?;
        step("capture sync dir", || capture.dir.sync_all())?;
        let ((_, temp), (name, _)) = (snapshot_names(capture.number), snapshot_names(number));
        // As for a segment's name: who changes the directory has the error of
        // its sync.
        let _numbers = self.numbers.lock();
        let dir = &self.dir.0;
        let renamed = step("snapshot rename", || Ok(renameat(dir, &temp, dir, &name)?));
        if let Err(e) = renamed {
            // It can have been done all the same, as a server of files may answer.
            let found = step("snapshot look", || {
                match statat(dir, &name, AtFlags::SYMLINK_NOFOLLOW) {
                    Err(Errno::NOENT) => Ok(false),
                    found => Ok(found.map(|_| true)?),
                }
            });
            if found.unwrap_or(true) {
                named(number);
            }
            return Err(e);
        }
        named(number);
        step("snapshot sync dir", || dir.sync_all())?;
        Ok(number)
    }

    /// Removes the directory of a capture or of a snapshot, by its number, with
    /// its links. One that is gone already is no error. A snapshot loses its name
    /// first: a start never finds one with a part of its links.
    ///
    /// A panic is an error too, as in [`TierDir::unlink_segment`].
    pub fn remove_capture(&self, number: u64) -> io::Result<()> {
        assert_unlocked();
        let (name, temp) = snapshot_names(number);
        let dir = &self.dir.0;
        catch_unwind(AssertUnwindSafe(|| {
            step("snapshot retire", || gone(renameat(dir, &name, dir, &temp)))?;
            let capture = match self.dir.open(&temp, DIRECTORY) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
                opened => opened?,
            };
            for file in SnapshotFile::all(&capture)? {
                step("capture unlink", || {
                    gone(unlinkat(&capture, file.name(), AtFlags::empty()))
                })?;
            }
            step("capture remove", || {
                gone(unlinkat(dir, &temp, AtFlags::REMOVEDIR))
            })
        }))
        .unwrap_or_else(|_| Err(io::Error::other("a panic while a capture was removed")))
    }

    /// The files in the directory of a snapshot, or of a capture that a start
    /// finds.
    pub(super) fn files_of(&self, number: u64, published: bool) -> io::Result<Vec<SnapshotFile>> {
        let (name, temp) = snapshot_names(number);
        let name = if published { name } else { temp };
        let files = self.dir.open(&name, DIRECTORY);
        files
            .and_then(|dir| SnapshotFile::all(&dir))
            .map_err(|e| of(&name, e))
    }

    /// The segments of a snapshot, open, each with the end of its records. They
    /// are the files in its own directory: one of the same name here that is
    /// another file, or that is gone, is linked anew. And the highest id it names.
    ///
    /// `NotFound` when there is no such snapshot, `InvalidData` when a file that
    /// it needs is not there or not the one it was.
    pub(super) fn open_snapshot(&self, number: u64) -> io::Result<(Vec<SnapshotSegment>, u32)> {
        let (snapshot, _) = snapshot_names(number);
        let dir = self.dir.open(&snapshot, DIRECTORY)?;
        let named = |name: &str, e| of(&format!("{snapshot}/{name}"), e);
        let manifest = self.read_manifest(&dir, number);
        let manifest = manifest.map_err(|e| named(MANIFEST, e))?;
        let mut segments = Vec::new();
        for (segment, end) in manifest.segments {
            let (name, _) = segment_names(segment);
            let opened = self.open_segment(&dir, segment, end);
            let opened = opened.map_err(|e| named(&name, e))?;
            self.link_again(&dir, &name, opened.inode)
                .map_err(|e| named(&name, e))?;
            segments.push(opened);
        }
        Ok((segments, manifest.last_id))
    }

    fn read_manifest(&self, dir: &File, number: u64) -> io::Result<Manifest> {
        let mut file = open_at(dir, MANIFEST, EXISTING).map_err(missing)?;
        let len = file.metadata()?.len();
        // A tier has no more segments than it gave out numbers.
        if len > Manifest::longest(self.numbers.lock().limit) {
            return Err(invalid("it is longer than one of this tier can be"));
        }
        let len = usize::try_from(len).map_err(io::Error::other)?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(len)?;
        Read::by_ref(&mut file)
            .take(len as u64)
            .read_to_end(&mut bytes)?;
        let manifest = Manifest::decode(&bytes)?;
        if (manifest.tier_id, manifest.seed, manifest.number) != (self.tier_id, self.seed, number) {
            return Err(invalid("it is another snapshot's"));
        }
        Ok(manifest)
    }

    fn open_segment(&self, dir: &File, number: u64, end: u32) -> io::Result<SnapshotSegment> {
        let (name, _) = segment_names(number);
        let mut file = open_at(dir, &name, EXISTING).map_err(missing)?;
        let stat = statat(dir, &*name, AtFlags::SYMLINK_NOFOLLOW)?;
        let len = u32::try_from(stat.st_size).map_err(io::Error::other)?;
        let mut header = [0; SEGMENT_HEADER_LEN];
        file.read_exact(&mut header).map_err(|e| match e.kind() {
            io::ErrorKind::UnexpectedEof => invalid("its header is cut short"),
            _ => e,
        })?;
        let header = SegmentHeader::decode(&header)?;
        if (header.tier_id, header.number) != (self.tier_id, number) {
            return Err(invalid("it is another segment's"));
        }
        if number >= self.numbers.lock().limit {
            return Err(invalid("its number is not below the identity file's limit"));
        }
        if end < header.region || end > len {
            return Err(invalid("it is shorter than its records"));
        }
        Ok(SnapshotSegment {
            header,
            file,
            end,
            len,
            inode: stat.st_ino,
        })
    }

    /// Has a segment's name here be the file with this inode in `from`.
    fn link_again(&self, from: &File, name: &str, inode: u64) -> io::Result<()> {
        match statat(&self.dir.0, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) if stat.st_ino == inode => return Ok(()),
            Ok(_) => self.unlink(name)?,
            Err(Errno::NOENT) => {}
            Err(e) => return Err(e.into()),
        }
        Ok(linkat(from, name, &self.dir.0, name, AtFlags::empty())?)
    }

    /// The bytes free in the tier's filesystem, for a process without privileges.
    pub fn free_bytes(&self) -> io::Result<u64> {
        let stat = fstatvfs(&self.dir.0)?;
        Ok(stat.f_bavail.saturating_mul(stat.f_frsize))
    }

    /// A number that no segment of this tier has had. After an error none was
    /// given out, and the next call tries again. One call in 1,024 writes and
    /// syncs the identity file.
    fn next_number(&self, numbers: &mut Numbers) -> io::Result<u64> {
        if numbers.next == numbers.limit {
            let limit = numbers
                .limit
                .checked_add(NUMBERS_AT_ONCE)
                .ok_or_else(|| io::Error::other("the tier has no segment number left"))?;
            self.publish(limit)?;
            numbers.limit = limit;
        }
        let number = numbers.next;
        numbers.next += 1;
        Ok(number)
    }

    /// Puts an identity file with this limit in place, durably.
    ///
    /// When only the directory's sync fails, the new file is in place but a
    /// power cut may bring the old one back. A second sync could then succeed
    /// without having written anything, so whoever tries again does it all
    /// again, with a new file.
    fn publish(&self, limit: u64) -> io::Result<()> {
        let bytes = Identity {
            tier_id: self.tier_id,
            seed: self.seed,
            limit,
        }
        .encode();
        let dir = &self.dir.0;
        // Not written over: it could be a link to the file in place.
        step("clear", || self.unlink(IDENTITY_TEMP))?;
        let new = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL;
        let mut file = step("create", || self.dir.open(IDENTITY_TEMP, new))?;
        step("write", || file.write_all(&bytes))?;
        step("sync", || file.sync_all())?;
        step("rename", || {
            Ok(renameat(dir, IDENTITY_TEMP, dir, IDENTITY)?)
        })?;
        step("sync dir", || dir.sync_all())
    }
}

/// A capture's own directory. Its name is temporary.
pub struct CaptureDir {
    number: u64,
    dir: File,
}

impl CaptureDir {
    pub fn number(&self) -> u64 {
        self.number
    }
}

/// A segment that a snapshot names.
pub(super) struct SnapshotSegment {
    pub header: SegmentHeader,
    pub file: File,
    /// Of its records.
    pub end: u32,
    /// Of the file.
    pub len: u32,
    pub inode: u64,
}

/// A file in the directory of a capture or a snapshot.
pub(super) struct SnapshotFile {
    /// `None` for the manifest.
    pub segment: Option<u64>,
    pub inode: u64,
    pub len: u64,
}

impl SnapshotFile {
    /// `InvalidData` when there is one that is not a snapshot's.
    fn all(dir: &File) -> io::Result<Vec<Self>> {
        let mut files = Vec::new();
        for entry in Dir::read_from(dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let text = name.to_str().unwrap_or_default();
            if matches!(text, "." | "..") {
                continue;
            }
            let segment = segment_number(text).filter(|_| !text.ends_with(".tmp"));
            let stat = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
            let known = segment.is_some() || text == MANIFEST;
            if !known || !FileType::from_raw_mode(stat.st_mode).is_file() {
                return Err(invalid(format!("it holds {name:?}, which is not its own")));
            }
            files.push(SnapshotFile {
                segment,
                inode: stat.st_ino,
                len: stat.st_size as u64,
            });
        }
        Ok(files)
    }

    fn name(&self) -> String {
        self.segment
            .map_or_else(|| MANIFEST.into(), |number| segment_names(number).0)
    }
}

/// A snapshot without a file that it needs is damaged, not absent. So is one with
/// a symbolic link there.
fn missing(e: io::Error) -> io::Error {
    match e.kind() {
        io::ErrorKind::NotFound => invalid("it is not there"),
        _ if e.raw_os_error() == Some(libc::ELOOP) => invalid("it is a symbolic link"),
        _ => e,
    }
}

/// The error, with the name of what it is about.
fn of(name: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{name} in the tier's directory: {e}"))
}

fn gone(done: rustix::io::Result<()>) -> io::Result<()> {
    match done {
        Err(e) if e != Errno::NOENT => Err(e.into()),
        _ => Ok(()),
    }
}

/// Why there is no new segment.
#[derive(Debug)]
pub struct NotMade {
    pub cause: io::Error,
    /// What its file was made for, when that could not be removed either: it
    /// takes space until [`TierDir::unlink_segment`] succeeds.
    pub leftover: Option<SegmentHeader>,
}

impl From<NotMade> for io::Error {
    fn from(not_made: NotMade) -> Self {
        not_made.cause
    }
}

impl From<io::Error> for NotMade {
    fn from(cause: io::Error) -> Self {
        NotMade {
            cause,
            leftover: None,
        }
    }
}

const NO_IDENTITY: &str = "the directory holds segments but no identity file";

/// One step of what is done to the disk, which a test can make fail.
pub(super) fn step<T>(_name: &'static str, run: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    #[cfg(test)]
    tests::fail_at(_name)?;
    let done = run();
    #[cfg(test)]
    tests::fail_after(_name)?;
    done
}

/// The directory, with an exclusive lock on it. The system lets go of the
/// lock when the process ends, however it ends.
///
/// Files are reached from this handle, never by the directory's path: when the
/// directory is moved, the tier goes on in it, and what is put in its place is
/// left alone.
struct Locked(File);

impl Locked {
    fn new(path: &Path) -> io::Result<Self> {
        // With the flag, a FIFO is refused at once and not waited for.
        let dir = File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY)
            .open(path)?;
        match dir.try_lock() {
            Ok(()) => Ok(Locked(dir)),
            Err(TryLockError::WouldBlock) => Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "the tier's directory is in use",
            )),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    fn open(&self, name: &str, flags: OFlags) -> io::Result<File> {
        open_at(&self.0, name, flags)
    }
}

/// For a file that is there: never another's through a link, nor a wait on a
/// FIFO.
const EXISTING: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK);
const DIRECTORY: OFlags = EXISTING.union(OFlags::DIRECTORY);

fn open_at(dir: &File, name: &str, flags: OFlags) -> io::Result<File> {
    // Segments hold values, which are for no other user.
    let mode = Mode::from_raw_mode(0o600);
    let flags = flags | OFlags::CLOEXEC;
    Ok(retry_on_intr(|| openat(dir, name, flags, mode))?.into())
}

impl Drop for Locked {
    /// Closing the file is not enough: a process being started has a copy of
    /// it, and with it the lock, until it runs its own program.
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// What the identity file says.
#[derive(Debug, PartialEq, Eq)]
struct Identity {
    tier_id: [u8; 16],
    seed: u64,
    limit: u64,
}

impl Identity {
    fn encode(&self) -> [u8; IDENTITY_LEN] {
        let mut out = [0; IDENTITY_LEN];
        out[..16].copy_from_slice(&self.tier_id);
        out[16..24].copy_from_slice(&self.seed.to_le_bytes());
        out[24..32].copy_from_slice(&self.limit.to_le_bytes());
        out[32..36].copy_from_slice(&IDENTITY_VERSION.to_le_bytes());
        let checksum = crc32c::crc32c(&out[..36]);
        out[36..].copy_from_slice(&checksum.to_le_bytes());
        out
    }

    fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() != IDENTITY_LEN {
            return Err(invalid("the tier's identity file has the wrong length"));
        }
        if u32::from_le_bytes(field(bytes, 36)) != crc32c::crc32c(&bytes[..36]) {
            return Err(invalid("the tier's identity file is damaged"));
        }
        if u32::from_le_bytes(field(bytes, 32)) != IDENTITY_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the tier's identity file is of a format this version does not know",
            ));
        }
        Ok(Identity {
            tier_id: field(bytes, 0),
            seed: u64::from_le_bytes(field(bytes, 16)),
            limit: u64::from_le_bytes(field(bytes, 24)),
        })
    }

    fn read(dir: &Locked) -> io::Result<Self> {
        let mut bytes = Vec::with_capacity(IDENTITY_LEN + 1);
        dir.open(IDENTITY, EXISTING)?
            .take(IDENTITY_LEN as u64 + 1)
            .read_to_end(&mut bytes)?;
        Self::decode(&bytes)
    }
}

/// What a tier's directory holds, by the names in it.
#[derive(Default)]
pub(super) struct Contents {
    identity: bool,
    /// The files of segments, those that were still being made included.
    pub segments: Vec<SnapshotFile>,
    /// The numbers of snapshots.
    pub snapshots: Vec<u64>,
    /// Of captures that were not published, or of snapshots that were being
    /// removed: no start needs them.
    pub captures: Vec<u64>,
    /// The highest number of any of them.
    last_number: Option<u64>,
}

impl Contents {
    /// `InvalidData` when there is a name that is not a tier's, or one of a
    /// tier's that is no regular file, or no directory where it has to be one.
    /// Either is left alone.
    fn of(dir: &Locked) -> io::Result<Self> {
        let mut found = Contents::default();
        for entry in Dir::read_from(&dir.0)? {
            let entry = entry?;
            let name = entry.file_name();
            let text = name.to_str().unwrap_or_default();
            // ext4 makes `lost+found` at the root of a filesystem.
            if matches!(text, "." | ".." | "lost+found") {
                continue;
            }
            let segment = segment_number(text);
            let snapshot = snapshot_number(text);
            let number = segment.or(snapshot.map(|(number, _)| number));
            if number.is_none() && text != IDENTITY && text != IDENTITY_TEMP {
                return Err(invalid(format!(
                    "the tier's directory holds a file that is not its own: {name:?}"
                )));
            }
            let stat = statat(&dir.0, name, AtFlags::SYMLINK_NOFOLLOW)?;
            let (wanted, what) = match snapshot {
                Some(_) => (FileType::Directory, "directory"),
                None => (FileType::RegularFile, "regular file"),
            };
            if FileType::from_raw_mode(stat.st_mode) != wanted {
                return Err(invalid(format!(
                    "{name:?} in the tier's directory is not a {what}"
                )));
            }
            found.identity |= text == IDENTITY;
            found.last_number = found.last_number.max(number);
            match snapshot {
                Some((number, true)) => found.snapshots.push(number),
                Some((number, false)) => found.captures.push(number),
                None if segment.is_some() => found.segments.push(SnapshotFile {
                    segment,
                    inode: stat.st_ino,
                    len: stat.st_size as u64,
                }),
                None => {}
            }
        }
        Ok(found)
    }
}

/// The name of a segment's file, and the one it has while it is made.
fn segment_names(number: u64) -> (String, String) {
    let name = format!("seg-{number}.dat");
    let temp = format!("{name}.tmp");
    (name, temp)
}

/// The number in one of [`segment_names`].
fn segment_number(name: &str) -> Option<u64> {
    let digits = name
        .strip_suffix(".tmp")
        .unwrap_or(name)
        .strip_prefix("seg-")?
        .strip_suffix(".dat")?;
    number(digits)
}

/// One name for each number: not `007` or `+7`.
fn number(digits: &str) -> Option<u64> {
    digits
        .parse()
        .ok()
        .filter(|n: &u64| n.to_string() == digits)
}

/// The name of a snapshot's directory, and the one that it has before it is
/// published and while it is removed.
fn snapshot_names(number: u64) -> (String, String) {
    (format!("snap-{number}"), format!("capture-{number}.tmp"))
}

/// The number in one of [`snapshot_names`], and whether it is a snapshot's.
fn snapshot_number(name: &str) -> Option<(u64, bool)> {
    if let Some(digits) = name.strip_prefix("snap-") {
        return Some((number(digits)?, true));
    }
    let digits = name.strip_prefix("capture-")?.strip_suffix(".tmp")?;
    Some((number(digits)?, false))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::fs;
    use std::io::ErrorKind::{
        AlreadyExists, InvalidData, InvalidInput, NotADirectory, NotFound, Other, Unsupported,
        WouldBlock,
    };
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    // A step made to fail is not run, and the kernel goes on with what it has:
    // no test here is a power cut.
    const STEPS: [&str; 6] = ["clear", "create", "write", "sync", "rename", "sync dir"];

    const SEGMENT_STEPS: [&str; 5] = [
        "segment create",
        "segment write",
        "segment sync",
        "segment rename",
        "segment sync dir",
    ];

    /// Called with each step before it.
    type Hook = Box<dyn FnMut(&'static str)>;

    thread_local! {
        static FAILING: Cell<[&'static str; 2]> = const { Cell::new([""; 2]) };
        static PANICS: Cell<bool> = const { Cell::new(false) };
        static AT_STEP: RefCell<Option<Hook>> = const { RefCell::new(None) };
    }

    /// The steps of all threads, in order, while a test wants them.
    static STEPS_TAKEN: Mutex<Vec<(std::thread::ThreadId, &str)>> = Mutex::new(Vec::new());

    pub(super) fn fail_at(step: &'static str) -> io::Result<()> {
        STEPS_TAKEN.lock().push((std::thread::current().id(), step));
        AT_STEP.with_borrow_mut(|hook| hook.iter_mut().for_each(|hook| hook(step)));
        if FAILING.get().contains(&step) {
            assert!(!PANICS.take(), "{step}, for the test");
            return Err(io::Error::other(step));
        }
        Ok(())
    }

    /// For a step that is done and gives an error: its name after `after `.
    pub(super) fn fail_after(step: &'static str) -> io::Result<()> {
        let failing = FAILING.get();
        let mut after = failing
            .iter()
            .filter_map(|name| name.strip_prefix("after "));
        match after.any(|name| name == step) {
            true => Err(io::Error::other(step)),
            false => Ok(()),
        }
    }

    /// Has `hook` called before each step of `run` on this thread.
    #[cfg(not(kividb_loom))]
    pub(in crate::tier) fn at_each_step<T>(
        hook: impl FnMut(&'static str) + 'static,
        run: impl FnOnce() -> T,
    ) -> T {
        AT_STEP.set(Some(Box::new(hook)));
        let result = run();
        AT_STEP.set(None);
        result
    }

    /// Runs `run` with this step failing on this thread.
    pub(in crate::tier) fn failing<T, E: Into<io::Error>>(
        step: &'static str,
        run: impl FnOnce() -> Result<T, E>,
    ) {
        failing_both([step; 2], run);
    }

    /// With two that fail: the first is the error.
    pub(in crate::tier) fn failing_both<T, E: Into<io::Error>>(
        steps: [&'static str; 2],
        run: impl FnOnce() -> Result<T, E>,
    ) {
        let result = with_failing(steps, run);
        let error: io::Error = result.err().expect("the step fails").into();
        assert_eq!(error.to_string(), steps[0]);
    }

    pub(in crate::tier) fn with_failing<T>(steps: [&'static str; 2], run: impl FnOnce() -> T) -> T {
        FAILING.set(steps);
        let result = run();
        FAILING.set([""; 2]);
        result
    }

    /// The first that fails does so by a panic.
    pub(in crate::tier) fn with_panic<T>(steps: [&'static str; 2], run: impl FnOnce() -> T) -> T {
        PANICS.set(true);
        with_failing(steps, run)
    }

    fn tier() -> (tempfile::TempDir, TierDir) {
        let dir = tempfile::tempdir().unwrap();
        let tier = TierDir::create(dir.path()).unwrap();
        (dir, tier)
    }

    fn open(dir: &tempfile::TempDir) -> TierDir {
        TierDir::open(dir.path()).unwrap()
    }

    fn next(tier: &TierDir) -> io::Result<u64> {
        tier.next_number(&mut tier.numbers.lock())
    }

    fn refused(opened: io::Result<TierDir>) -> io::Error {
        opened.err().expect("refused")
    }

    fn identity_file(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().join(IDENTITY)
    }

    fn in_place(path: &Path) -> Identity {
        Identity::decode(&fs::read(path.join(IDENTITY)).unwrap()).unwrap()
    }

    /// The limit of the identity file in place.
    fn limit(path: &Path) -> u64 {
        in_place(path).limit
    }

    fn write_limit(dir: &tempfile::TempDir, limit: u64) {
        let identity = Identity {
            tier_id: [7; 16],
            seed: 9,
            limit,
        };
        fs::write(identity_file(dir), identity.encode()).unwrap();
    }

    fn take(tier: &TierDir, count: u64) -> Vec<u64> {
        (0..count).map(|_| next(tier).unwrap()).collect()
    }

    // Made by a separate encoder written from the specification.
    #[rustfmt::skip]
    const BYTES: [u8; 40] = [
        0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, // tier id
        0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf,
        0xef, 0xcd, 0xab, 0x89, 0x67, 0x45, 0x23, 0x01, // seed
        0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, // limit
        0x01, 0x00, 0x00, 0x00, // version
        0x93, 0x9d, 0x73, 0x7e,
    ];

    #[test]
    fn an_identity_file_has_the_specified_bytes() {
        let identity = Identity {
            tier_id: field(&BYTES, 0),
            seed: 0x0123_4567_89ab_cdef,
            limit: 0x0102_0304_0506_0708,
        };
        assert_eq!(identity.encode(), BYTES);
        assert_eq!(Identity::decode(&BYTES).unwrap(), identity);
    }

    #[test]
    fn a_damaged_identity_is_refused_and_kept() {
        let mut damaged = vec![Vec::new(), vec![0; 40], [&BYTES[..], &[0]].concat()];
        damaged.extend((1..40).map(|len| BYTES[..len].to_vec()));
        damaged.extend((0..320).map(|bit| {
            let mut bytes = BYTES.to_vec();
            bytes[bit / 8] ^= 1 << (bit % 8);
            bytes
        }));
        let dir = tempfile::tempdir().unwrap();
        for bytes in damaged {
            fs::write(identity_file(&dir), &bytes).unwrap();
            assert_eq!(refused(TierDir::open(dir.path())).kind(), InvalidData);
            assert_eq!(refused(TierDir::create(dir.path())).kind(), AlreadyExists);
            assert_eq!(fs::read(identity_file(&dir)).unwrap(), bytes);
        }

        let mut newer = BYTES;
        newer[32] = 2;
        let checksum = crc32c::crc32c(&newer[..36]);
        newer[36..].copy_from_slice(&checksum.to_le_bytes());
        fs::write(identity_file(&dir), newer).unwrap();
        assert_eq!(refused(TierDir::open(dir.path())).kind(), Unsupported);
        assert_eq!(fs::read(identity_file(&dir)).unwrap(), newer);
    }

    #[test]
    fn a_tier_keeps_its_id_and_seed() {
        let (dir, tier) = tier();
        let made = (tier.tier_id(), tier.seed());
        assert_eq!((made.0[6] >> 4, made.0[8] >> 6), (4, 2), "a random UUID");
        take(&tier, 1025);
        drop(tier);
        for _ in 0..3 {
            let tier = open(&dir);
            assert_eq!((tier.tier_id(), tier.seed()), made);
            take(&tier, 1);
        }
        let (_dir, another) = self::tier();
        assert_ne!(another.tier_id(), made.0);
        assert_ne!(another.seed(), made.1);
    }

    #[test]
    fn a_tier_is_made_only_where_there_is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(refused(TierDir::open(dir.path())).kind(), NotFound);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        drop(TierDir::create(dir.path()).unwrap());
        let made = fs::read(identity_file(&dir)).unwrap();
        assert_eq!(refused(TierDir::create(dir.path())).kind(), AlreadyExists);
        assert_eq!(fs::read(identity_file(&dir)).unwrap(), made);

        let nowhere = dir.path().join("none");
        assert_eq!(refused(TierDir::create(&nowhere)).kind(), NotFound);
        assert_eq!(refused(TierDir::open(&nowhere)).kind(), NotFound);
    }

    /// The umask takes nothing away here. It is the whole process's, so this
    /// has one of its own.
    #[test]
    fn its_files_are_for_no_other_user() {
        const CHILD: &str = "KIVIDB_TIER_MODES_TEST_CHILD";
        if let Some(dir) = std::env::var_os(CHILD) {
            // SAFETY: umask has no preconditions.
            unsafe { libc::umask(0) };
            let tier = TierDir::create(dir.as_ref()).unwrap();
            // The first number raises the limit, with a new identity file.
            tier.create_segment(64, 64).unwrap();
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "tier::identity::tests::its_files_are_for_no_other_user",
                "--exact",
            ])
            .env(CHILD, dir.path())
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(child.success());
        assert_eq!(names(&dir), ["identity", "seg-0.dat"]);
        for name in names(&dir) {
            let file = fs::metadata(dir.path().join(&name)).unwrap();
            assert_eq!(file.permissions().mode() & 0o777, 0o600, "{name}");
        }
    }

    #[test]
    fn a_directory_has_one_opener() {
        let (dir, tier) = tier();
        assert_eq!(refused(TierDir::open(dir.path())).kind(), WouldBlock);
        assert_eq!(refused(TierDir::create(dir.path())).kind(), WouldBlock);
        // The lock is the directory's, not a file's that a raise replaces.
        take(&tier, 1);
        assert_eq!(refused(TierDir::open(dir.path())).kind(), WouldBlock);
        drop(tier);
        open(&dir);
    }

    #[test]
    fn a_moved_directory_takes_the_tier_with_it() {
        let parent = tempfile::tempdir().unwrap();
        let (path, moved) = (parent.path().join("tier"), parent.path().join("moved"));
        fs::create_dir(&path).unwrap();
        let tier = TierDir::create(&path).unwrap();
        take(&tier, 1024);
        fs::rename(&path, &moved).unwrap();
        fs::create_dir(&path).unwrap();
        drop(TierDir::create(&path).unwrap());
        let another = fs::read(path.join(IDENTITY)).unwrap();

        assert_eq!(take(&tier, 1), [1024]);
        assert_eq!(limit(&moved), 2048);
        assert_eq!(fs::read(path.join(IDENTITY)).unwrap(), another);
        assert_eq!(refused(TierDir::open(&moved)).kind(), WouldBlock);
        drop(tier);
        assert_eq!(take(&TierDir::open(&moved).unwrap(), 1), [2048]);
    }

    #[test]
    fn a_directory_replaced_during_a_start_is_not_mixed_with_the_new_one() {
        let parent = tempfile::tempdir().unwrap();
        let (path, moved) = (parent.path().join("tier"), parent.path().join("moved"));
        fs::create_dir(&path).unwrap();
        let tier_id = TierDir::create(&path).unwrap().tier_id();
        let dir = Locked::new(&path).unwrap();
        fs::rename(&path, &moved).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("unknown"), "").unwrap();
        assert!(Contents::of(&dir).unwrap().identity);
        assert_eq!(Identity::read(&dir).unwrap().tier_id, tier_id);
    }

    /// What `run` returns, on a thread of its own: a wait for a FIFO's writer
    /// fails the test and does not hang it.
    fn at_once<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || done.send(run()));
        wait.recv_timeout(Duration::from_secs(20)).expect("waits")
    }

    fn make_fifo(path: &Path) {
        let made = Command::new("mkfifo").arg(path).status().unwrap();
        assert!(made.success());
    }

    #[test]
    fn a_name_of_the_tiers_that_is_no_regular_file_is_refused_and_kept() {
        let (other, tier) = tier();
        drop(tier);
        let target = identity_file(&other);
        let kept = fs::read(&target).unwrap();
        let make = |kind, at: &Path| match kind {
            "a link to another tier's" => std::os::unix::fs::symlink(&target, at).unwrap(),
            "a link to nothing" => std::os::unix::fs::symlink("nothing", at).unwrap(),
            "a directory" => fs::create_dir(at).unwrap(),
            "a FIFO" => make_fifo(at),
            _ => drop(std::os::unix::net::UnixListener::bind(at).unwrap()),
        };
        for kind in [
            "a link to another tier's",
            "a link to nothing",
            "a directory",
            "a FIFO",
            "a socket",
        ] {
            for name in [IDENTITY, IDENTITY_TEMP, "seg-0.dat", "seg-0.dat.tmp"] {
                let (dir, tier) = self::tier();
                drop(tier);
                let at = dir.path().join(name);
                let _ = fs::remove_file(&at);
                make(kind, &at);
                let made = fs::symlink_metadata(&at).unwrap().file_type();
                for start in [TierDir::open, TierDir::create] {
                    let path = dir.path().to_owned();
                    let error = refused(at_once(move || start(&path)));
                    assert_eq!(error.kind(), InvalidData, "{name}, {kind}: {error}");
                    assert!(error.to_string().contains(name), "{error}");
                    assert_eq!(fs::symlink_metadata(&at).unwrap().file_type(), made);
                }
            }
        }
        assert_eq!(fs::read(&target).unwrap(), kept);
    }

    /// As if one took the file's place after the names were checked.
    #[test]
    fn an_identity_is_read_from_no_link_and_no_fifo() {
        let (other, tier) = tier();
        drop(tier);
        let dir = tempfile::tempdir().unwrap();
        for fifo in [false, true] {
            if fifo {
                make_fifo(&identity_file(&dir));
            } else {
                std::os::unix::fs::symlink(identity_file(&other), identity_file(&dir)).unwrap();
            }
            let locked = Locked::new(dir.path()).unwrap();
            assert!(at_once(move || Identity::read(&locked)).is_err());
            fs::remove_file(identity_file(&dir)).unwrap();
        }
    }

    #[test]
    fn a_tiers_path_that_is_no_directory_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (file, fifo) = (dir.path().join("file"), dir.path().join("fifo"));
        fs::write(&file, "").unwrap();
        make_fifo(&fifo);
        for path in [file, fifo] {
            for start in [TierDir::open, TierDir::create] {
                let path = path.clone();
                let error = refused(at_once(move || start(&path)));
                assert_eq!(error.kind(), NotADirectory);
            }
        }
    }

    #[test]
    fn unknown_files_are_refused_and_kept() {
        for name in [
            "notes.txt",
            ".hidden",
            "seg-1",
            "seg-.dat",
            "seg-01.dat",
            "seg-+1.dat",
            "seg--1.dat",
            "seg-1.dat.tmp.tmp",
            "seg-18446744073709551616.dat",
            "identity.tmp.tmp",
            "lost+found.tmp",
            "snap-",
            "snap-01",
            "snap-1.tmp",
            "capture-1",
            "capture-01.tmp",
            // Directories, were they a snapshot's or a capture's.
            "snap-1",
            "capture-1.tmp",
        ] {
            let (dir, tier) = tier();
            drop(tier);
            let unknown = dir.path().join(name);
            fs::write(&unknown, "kept").unwrap();
            let error = refused(TierDir::open(dir.path()));
            assert_eq!(error.kind(), InvalidData, "{name}");
            assert!(error.to_string().contains(name), "{error}");
            fs::remove_file(identity_file(&dir)).unwrap();
            assert_eq!(refused(TierDir::create(dir.path())).kind(), InvalidData);
            assert_eq!(fs::read(&unknown).unwrap(), b"kept");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn lost_and_found_is_left_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let lost = dir.path().join("lost+found");
        fs::create_dir(&lost).unwrap();
        fs::write(lost.join("#12"), "kept").unwrap();
        fs::set_permissions(&lost, fs::Permissions::from_mode(0o000)).unwrap();
        take(&TierDir::create(dir.path()).unwrap(), 1);
        take(&open(&dir), 1);
        fs::set_permissions(&lost, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(fs::read(lost.join("#12")).unwrap(), b"kept");
    }

    #[test]
    fn segments_are_refused_and_kept() {
        for (name, kind) in [
            ("seg-0.dat", Unsupported),
            ("seg-1023.dat", Unsupported),
            ("seg-1023.dat.tmp", Unsupported),
            ("seg-1024.dat", InvalidData),
            ("seg-1024.dat.tmp", InvalidData),
            ("seg-18446744073709551615.dat", InvalidData),
        ] {
            let (dir, tier) = tier();
            take(&tier, 1);
            drop(tier);
            // Whichever the directory lists first.
            for lower in 1..20 {
                fs::write(dir.path().join(format!("seg-{lower}.dat")), "").unwrap();
            }
            fs::write(dir.path().join(name), "kept").unwrap();
            let error = refused(TierDir::open(dir.path()));
            assert_eq!(error.kind(), kind, "{name}: {error}");

            fs::remove_file(identity_file(&dir)).unwrap();
            for opened in [TierDir::open(dir.path()), TierDir::create(dir.path())] {
                let error = refused(opened);
                assert_eq!(error.kind(), InvalidData);
                assert_eq!(error.to_string(), NO_IDENTITY);
            }
            assert!(!identity_file(&dir).exists(), "no new seed");
            assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"kept");
        }
    }

    #[test]
    fn a_start_numbers_from_the_limit() {
        let (dir, tier) = tier();
        assert_eq!(take(&tier, 3), [0, 1, 2]);
        drop(tier);
        let found = fs::read(identity_file(&dir)).unwrap();
        for _ in 0..3 {
            open(&dir);
        }
        assert_eq!(fs::read(identity_file(&dir)).unwrap(), found);
        let tier = open(&dir);
        assert_eq!(limit(dir.path()), 1024);
        assert_eq!(take(&tier, 2), [1024, 1025]);
        assert_eq!(limit(dir.path()), 2048);
    }

    #[test]
    fn the_limit_is_raised_when_it_is_reached() {
        let (dir, tier) = tier();
        for number in 0..3000 {
            assert_eq!(next(&tier).unwrap(), number);
            assert_eq!(limit(dir.path()), (number / 1024 + 1) * 1024);
        }
        drop(tier);
        assert_eq!(take(&open(&dir), 1), [3072]);
    }

    #[test]
    fn a_failed_raise_gives_out_no_number() {
        for step in STEPS {
            let (dir, tier) = tier();
            take(&tier, 1024);
            let before = fs::read(identity_file(&dir)).unwrap();
            for _ in 0..3 {
                failing(step, || next(&tier));
                if step == "sync dir" {
                    assert_eq!(limit(dir.path()), 2048, "renamed all the same");
                } else {
                    assert_eq!(fs::read(identity_file(&dir)).unwrap(), before, "{step}");
                }
            }
            assert_eq!(take(&tier, 1025), Vec::from_iter(1024..2049), "{step}");
            assert_eq!(limit(dir.path()), 3072);
        }
    }

    #[test]
    fn either_outcome_of_a_failed_sync_is_safe() {
        for lost in [false, true] {
            let (dir, tier) = tier();
            take(&tier, 1024);
            let before = fs::read(identity_file(&dir)).unwrap();
            failing("sync dir", || next(&tier));
            drop(tier);
            // What a power cut could bring back, put there by hand.
            if lost {
                fs::write(identity_file(&dir), &before).unwrap();
            }
            let next = take(&open(&dir), 1);
            assert_eq!(next, [if lost { 1024 } else { 2048 }]);
        }
    }

    #[test]
    fn a_start_after_a_failed_raise_works() {
        for step in STEPS {
            let (dir, tier) = tier();
            take(&tier, 1024);
            failing(step, || next(&tier));
            drop(tier);
            let temp = dir.path().join(IDENTITY_TEMP);
            if step == "write" {
                fs::write(&temp, &BYTES[..17]).unwrap();
            }
            let first = take(&open(&dir), 1)[0];
            assert!(first >= 1024, "{step}: {first}");
            assert!(!temp.exists());
        }
    }

    #[test]
    fn a_failed_start_leaves_no_tier_or_a_whole_one() {
        for step in STEPS {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir(dir.path().join("lost+found")).unwrap();
            failing(step, || TierDir::create(dir.path()));
            assert!(dir.path().join("lost+found").exists());
            if step == "sync dir" {
                let made = in_place(dir.path());
                assert_eq!(refused(TierDir::create(dir.path())).kind(), AlreadyExists);
                let tier = open(&dir);
                assert_eq!((tier.tier_id(), tier.seed()), (made.tier_id, made.seed));
                assert_eq!(take(&tier, 1), [0]);
            } else {
                assert!(!identity_file(&dir).exists(), "{step}");
                assert_eq!(refused(TierDir::open(dir.path())).kind(), NotFound);
                take(&TierDir::create(dir.path()).unwrap(), 1);
            }
        }
    }

    #[test]
    fn a_leftover_that_links_the_identity_is_not_written_through() {
        let (dir, tier) = tier();
        let before = fs::read(identity_file(&dir)).unwrap();
        fs::hard_link(identity_file(&dir), dir.path().join(IDENTITY_TEMP)).unwrap();
        failing("write", || next(&tier));
        assert_eq!(fs::read(identity_file(&dir)).unwrap(), before);
        assert_eq!(take(&tier, 1), [0]);
    }

    #[test]
    fn a_leftover_that_cannot_be_removed_is_reported() {
        let (dir, tier) = tier();
        let before = fs::read(identity_file(&dir)).unwrap();
        let temp = dir.path().join(IDENTITY_TEMP);
        fs::create_dir(&temp).unwrap();
        let error = next(&tier).unwrap_err();
        assert_ne!(
            error.kind(),
            AlreadyExists,
            "why it stays, not that it does"
        );
        assert_eq!(fs::read(identity_file(&dir)).unwrap(), before);
        fs::remove_dir(&temp).unwrap();
        assert_eq!(take(&tier, 1), [0]);
    }

    #[test]
    fn numbers_run_out_without_wrapping() {
        let dir = tempfile::tempdir().unwrap();
        write_limit(&dir, u64::MAX - 1024);
        let tier = open(&dir);
        let last = take(&tier, 1024);
        assert_eq!(last, Vec::from_iter(u64::MAX - 1024..u64::MAX));
        for _ in 0..2 {
            assert_eq!(next(&tier).unwrap_err().kind(), Other);
        }
        assert_eq!(limit(dir.path()), u64::MAX);
        drop(tier);
        for limit_found in [u64::MAX, u64::MAX - 1023] {
            write_limit(&dir, limit_found);
            assert!(next(&open(&dir)).is_err());
            assert_eq!(limit(dir.path()), limit_found);
        }
    }

    /// Half of the threads fail to sync the directory, when it is they who
    /// raise the limit.
    #[test]
    fn threads_share_the_numbers() {
        let (dir, tier) = tier();
        let mut taken: Vec<u64> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..8)
                .map(|thread| {
                    let (dir, tier) = (dir.path(), &tier);
                    scope.spawn(move || {
                        FAILING.set([if thread % 2 == 1 { "sync dir" } else { "" }; 2]);
                        let take = |_| {
                            let number = next(tier).ok()?;
                            assert!(number < limit(dir));
                            Some(number)
                        };
                        (0..1500).filter_map(take).collect::<Vec<_>>()
                    })
                })
                .collect();
            threads
                .into_iter()
                .flat_map(|t| t.join().unwrap())
                .collect()
        });
        taken.sort_unstable();
        assert!(taken.len() >= 4 * 1500);
        assert_eq!(taken, Vec::from_iter(0..taken.len() as u64));
    }

    /// Killed when a test lets go of it, a failed one too.
    struct Running(Child);

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn names(dir: &tempfile::TempDir) -> Vec<String> {
        let names = fs::read_dir(dir.path()).unwrap();
        let mut names: Vec<_> = names
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_segments_file_has_its_header_and_its_number() {
        let (dir, tier) = tier();
        for number in 0..3 {
            let (header, mut file) = tier.create_segment(4096, 512).unwrap();
            let expected = SegmentHeader {
                region: 4096,
                align: 512,
                number,
                tier_id: tier.tier_id(),
            };
            assert_eq!(header, expected);
            let bytes = fs::read(dir.path().join(format!("seg-{number}.dat"))).unwrap();
            assert_eq!(bytes.len(), 4096);
            assert_eq!(SegmentHeader::decode(&bytes).unwrap(), header);
            assert!(bytes[64..].iter().all(|&byte| byte == 0));
            file.write_all(b"records").unwrap();
            let mut read = Vec::new();
            io::Seek::rewind(&mut file).unwrap();
            file.read_to_end(&mut read).unwrap();
            assert_eq!(read[4096..], *b"records", "it is open to read and write");
        }
        assert_eq!(limit(dir.path()), 1024);
        tier.unlink_segment(1).unwrap();
        tier.unlink_segment(1).unwrap();
        assert_eq!(names(&dir), ["identity", "seg-0.dat", "seg-2.dat"]);
        drop(tier);
        assert_eq!(refused(TierDir::open(dir.path())).kind(), Unsupported);
    }

    #[test]
    fn a_segment_with_a_bad_alignment_is_refused() {
        let (dir, tier) = tier();
        for (region, align) in [(4096, 0), (4096, 513), (4097, 512), (0, 64), (32, 32)] {
            let error = tier.create_segment(region, align).unwrap_err();
            assert_eq!(error.cause.kind(), InvalidInput, "{region}, {align}");
        }
        assert_eq!(names(&dir), ["identity"]);
    }

    /// Whichever step fails there is no segment: none that could take a
    /// record before its name is durable, and none that a start would find.
    #[test]
    fn a_segment_is_made_whole_or_not_at_all() {
        let (dir, tier) = tier();
        for (number, step) in (0..).zip(SEGMENT_STEPS) {
            failing(step, || tier.create_segment(64, 64));
            assert_eq!(names(&dir), ["identity"], "{step}");
            assert_eq!(tier.numbers.lock().next, number + 1, "{step}");
        }
        let (header, _file) = tier.create_segment(64, 64).unwrap();
        assert_eq!(header.number, 5);
        failing("segment unlink", || tier.unlink_segment(5));
        assert_eq!(names(&dir), ["identity", "seg-5.dat"]);
        for (number, step) in (6..).zip(&SEGMENT_STEPS[1..]) {
            let made = with_failing([step, "segment unlink"], || tier.create_segment(64, 64));
            let NotMade { cause, leftover } = made.unwrap_err();
            assert_eq!(cause.to_string(), *step);
            assert_eq!(leftover.expect("its file is there").number, number);
            assert_eq!(names(&dir).len(), 3, "{step}");
            tier.unlink_segment(number).unwrap();
            assert_eq!(names(&dir), ["identity", "seg-5.dat"], "{step}");
        }
        for step in STEPS {
            let left = {
                let numbers = tier.numbers.lock();
                numbers.limit - numbers.next
            };
            take(&tier, left);
            failing(step, || tier.create_segment(64, 64));
            assert_eq!(names(&dir).last().unwrap(), "seg-5.dat", "{step}");
            take(&tier, 1);
        }
    }

    const REUSE_STEPS: [&str; 5] = [
        "reuse take",
        "reuse write",
        "reuse sync",
        "reuse rename",
        "reuse sync dir",
    ];

    #[test]
    fn a_file_used_again_has_a_new_header_and_a_new_number() {
        let (dir, tier) = tier();
        let (old, file) = tier.create_segment(128, 64).unwrap();
        file.write_all_at(&[7; 300], 64).unwrap();
        let header = tier.reuse_segment(old.number, &file, 128, 64).unwrap();
        assert_eq!(header.number, old.number + 1);
        assert_eq!(names(&dir), ["identity", "seg-1.dat"]);
        let bytes = fs::read(dir.path().join("seg-1.dat")).unwrap();
        assert_eq!(SegmentHeader::decode(&bytes).unwrap(), header);
        assert_eq!(bytes[64..128], [0; 64]);
        assert_eq!(bytes[128..], [7; 236], "it is as long as it was");
        drop(tier);
        assert_eq!(take(&recovered(&dir), 1), [1024]);
    }

    fn recovered(dir: &tempfile::TempDir) -> TierDir {
        TierDir::recover(dir.path()).unwrap().0
    }

    /// Whichever step fails, its file goes, under the name it has then. If it cannot,
    /// that is said.
    #[test]
    fn a_file_that_is_not_used_again_is_gone_or_named() {
        for panics in [false, true] {
            let (dir, tier) = tier();
            let mut next = 0;
            for step in REUSE_STEPS {
                for second in [step, "segment unlink"] {
                    let (old, file) = tier.create_segment(64, 64).unwrap();
                    assert_eq!(old.number, next);
                    let reuse = || tier.reuse_segment(old.number, &file, 64, 64);
                    let made = match panics {
                        true => with_panic([step, second], reuse),
                        false => with_failing([step, second], reuse),
                    };
                    let NotMade { cause, leftover } = made.unwrap_err();
                    if !panics {
                        assert_eq!(cause.to_string(), step);
                    }
                    let Some(leftover) = leftover else {
                        assert_eq!(second, step);
                        assert_eq!(names(&dir), ["identity"], "{step}");
                        next += 2;
                        continue;
                    };
                    assert_eq!(leftover.number, old.number + 1, "{step}");
                    assert_eq!(names(&dir).len(), 2, "{step}");
                    for number in [old.number, leftover.number] {
                        tier.unlink_segment(number).unwrap();
                    }
                    assert_eq!(names(&dir), ["identity"], "{step}");
                    next += 2;
                }
            }
        }
        // No number, no segment.
        for step in STEPS {
            let (dir, tier) = tier();
            take(&tier, 1023);
            let (old, file) = tier.create_segment(64, 64).unwrap();
            failing(step, || tier.reuse_segment(old.number, &file, 64, 64));
            assert!(
                names(&dir).iter().all(|name| !name.starts_with("seg-")),
                "{step}"
            );
        }
    }

    #[test]
    fn a_panic_leaves_no_file_that_is_not_named() {
        let (dir, tier) = tier();
        for (number, step) in (0..).step_by(2).zip(&SEGMENT_STEPS[1..]) {
            let made = with_panic([step; 2], || tier.create_segment(64, 64));
            assert!(made.unwrap_err().leftover.is_none(), "{step}");
            assert_eq!(names(&dir), ["identity"], "{step}");
            let made = with_panic([step, "segment unlink"], || tier.create_segment(64, 64));
            let leftover = made.unwrap_err().leftover.expect("its file is there");
            assert_eq!(leftover.number, number + 1, "{step}");
            assert_eq!(names(&dir).len(), 2, "{step}");
            tier.unlink_segment(leftover.number).unwrap();
        }
        assert_eq!(tier.create_segment(64, 64).unwrap().0.number, 8);
    }

    #[test]
    fn a_file_in_the_way_of_a_segment_is_kept() {
        let (dir, tier) = tier();
        let other = dir.path().join("seg-0.dat.tmp");
        fs::write(&other, "another's").unwrap();
        let error = tier.create_segment(64, 64).unwrap_err();
        assert_eq!(error.cause.kind(), AlreadyExists);
        assert!(error.leftover.is_none(), "it is not the tier's");
        assert_eq!(fs::read(&other).unwrap(), b"another's");
        assert_eq!(tier.create_segment(64, 64).unwrap().0.number, 1);
    }

    /// The header is synced before the name is given, and the name before the
    /// segment is; and between a rename and the sync of the directory nobody
    /// else renames or syncs there, so that a failure reaches whose it is.
    #[test]
    fn a_change_of_the_directory_is_synced_by_whoever_made_it() {
        let (_dir, tier) = tier();
        take(&tier, 1000);
        let threads: Vec<_> = std::thread::scope(|scope| {
            let make = || {
                for _ in 0..30 {
                    tier.create_segment(64, 64).unwrap();
                }
                std::thread::current().id()
            };
            let threads: Vec<_> = (0..4).map(|_| scope.spawn(make)).collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let steps = STEPS_TAKEN.lock().clone();
        let mut steps = steps.iter().filter(|(thread, _)| threads.contains(thread));
        let (mut segments, mut raises) = (0, 0);
        while let Some(&(thread, first)) = steps.next() {
            let whole: &[&str] = match first {
                "clear" => &STEPS,
                _ => &SEGMENT_STEPS,
            };
            assert_eq!(first, whole[0]);
            for &step in &whole[1..] {
                assert_eq!(steps.next(), Some(&(thread, step)));
            }
            segments += usize::from(whole.len() == SEGMENT_STEPS.len());
            raises += usize::from(whole.len() == STEPS.len());
        }
        assert_eq!((segments, raises), (120, 1));
    }

    /// Processes that take numbers until they are killed. The kernel keeps
    /// what they wrote, so this is not a power cut.
    #[test]
    fn a_killed_process_leaves_the_lock_and_no_number_to_use_again() {
        const CHILD: &str = "KIVIDB_TIER_NUMBERS_TEST_CHILD";
        if let Some(dir) = std::env::var_os(CHILD) {
            let (dir, since) = (PathBuf::from(dir), Instant::now());
            let tier = TierDir::open(&dir.join("tier")).unwrap();
            let mut taken = File::options()
                .append(true)
                .open(dir.join("taken"))
                .unwrap();
            // It ends by itself if the test is killed.
            while since.elapsed().as_secs() < 60 {
                let line = format!("{}\n", next(&tier).unwrap());
                taken.write_all(line.as_bytes()).unwrap();
            }
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (path, taken) = (dir.path().join("tier"), dir.path().join("taken"));
        fs::create_dir(&path).unwrap();
        drop(TierDir::create(&path).unwrap());
        File::create(&taken).unwrap();
        let len = || fs::metadata(&taken).unwrap().len();
        let mut numbers = Vec::new();
        for round in 1..=4 {
            let (found, before, enough) = (limit(&path), numbers.len(), len() + round * 3000);
            let mut child = Running(
                Command::new(std::env::current_exe().unwrap())
                    .args([
                        "tier::identity::tests::a_killed_process_leaves_the_lock_and_no_number_to_use_again",
                        "--exact",
                        "--test-threads=1",
                    ])
                    .env(CHILD, dir.path())
                    .stdout(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            while len() < enough {
                assert!(child.0.try_wait().unwrap().is_none(), "the child stopped");
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(refused(TierDir::open(&path)).kind(), WouldBlock);
            drop(child);

            let lines = fs::read_to_string(&taken).unwrap();
            assert!(lines.ends_with('\n'), "a line is cut short");
            numbers = lines.lines().map(|n| n.parse::<u64>().unwrap()).collect();
            assert_eq!(numbers[before], found);
            // The last number taken may not have been written down. It is
            // below the limit too, which the next round starts from.
            assert!(numbers.last() < Some(&limit(&path)));
        }
        assert!(numbers.is_sorted_by(|a, b| a < b), "{numbers:?}");
        drop(TierDir::open(&path).unwrap());
    }
}
