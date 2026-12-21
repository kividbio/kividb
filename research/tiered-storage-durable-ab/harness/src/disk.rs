use crate::check::Mark;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::FileExt;
use std::path::PathBuf;

/// The engine directory ("") and the store directory ("store"). Every mutating call is a possible crash point.
pub trait Disk {
    fn create(&mut self, name: &str) -> io::Result<()>;
    fn write_at(&mut self, name: &str, off: u64, data: &[u8]) -> io::Result<usize>;
    fn read_at(&mut self, name: &str, off: u64, len: usize) -> io::Result<Vec<u8>>;
    fn len(&mut self, name: &str) -> io::Result<u64>;
    fn sync_data(&mut self, name: &str) -> io::Result<()>;
    /// `dir` is "" for the engine's directory or "store" for the segment directory.
    fn sync_dir(&mut self, dir: &str) -> io::Result<()>;
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()>;
    fn unlink(&mut self, name: &str) -> io::Result<()>;
    /// Names in `dir`, each with its directory prefix.
    fn list(&mut self, dir: &str) -> Vec<String>;
    fn exists(&mut self, name: &str) -> bool;
    /// What the engine has promised so far; the checker reads the last one before a crash.
    fn mark(&mut self, _m: &Mark) {}

    fn read_all(&mut self, name: &str) -> io::Result<Vec<u8>> {
        let len = self.len(name)?;
        self.read_at(name, 0, len as usize)
    }
}

/// Real files. Used for the process-kill layer (L1) only: it says nothing about power loss.
pub struct RealDisk {
    dir: PathBuf,
    ops: u64,
    pub exit_after: Option<u64>,
    pub print_marks: bool,
}

impl RealDisk {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let _ = fs::create_dir_all(dir.join("store"));
        RealDisk { dir, ops: 0, exit_after: None, print_marks: false }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    // Exits before the next mutating call once the budget is spent, leaving the page cache as it is.
    fn step(&mut self) {
        self.ops += 1;
        if let Some(limit) = self.exit_after {
            if self.ops > limit {
                let _ = io::stdout().flush();
                std::process::exit(86);
            }
        }
    }
}

impl Disk for RealDisk {
    fn create(&mut self, name: &str) -> io::Result<()> {
        self.step();
        OpenOptions::new().write(true).create_new(true).open(self.path(name))?;
        Ok(())
    }

    fn write_at(&mut self, name: &str, off: u64, data: &[u8]) -> io::Result<usize> {
        self.step();
        let f = OpenOptions::new().write(true).open(self.path(name))?;
        f.write_all_at(data, off)?;
        Ok(data.len())
    }

    fn read_at(&mut self, name: &str, off: u64, len: usize) -> io::Result<Vec<u8>> {
        let f = File::open(self.path(name))?;
        let mut buf = vec![0u8; len];
        let mut got = 0;
        while got < len {
            let n = f.read_at(&mut buf[got..], off + got as u64)?;
            if n == 0 {
                break;
            }
            got += n;
        }
        buf.truncate(got);
        Ok(buf)
    }

    fn len(&mut self, name: &str) -> io::Result<u64> {
        Ok(fs::metadata(self.path(name))?.len())
    }

    fn sync_data(&mut self, name: &str) -> io::Result<()> {
        self.step();
        OpenOptions::new().write(true).open(self.path(name))?.sync_data()
    }

    fn sync_dir(&mut self, dir: &str) -> io::Result<()> {
        self.step();
        File::open(self.dir.join(dir))?.sync_all()
    }

    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.step();
        fs::rename(self.path(from), self.path(to))
    }

    fn unlink(&mut self, name: &str) -> io::Result<()> {
        self.step();
        fs::remove_file(self.path(name))
    }

    fn list(&mut self, dir: &str) -> Vec<String> {
        let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        let mut names: Vec<String> = fs::read_dir(self.dir.join(dir))
            .map(|it| {
                it.filter_map(|e| {
                    let e = e.ok()?;
                    e.file_type().ok()?.is_file().then_some(())?;
                    Some(format!("{prefix}{}", e.file_name().into_string().ok()?))
                })
                .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn exists(&mut self, name: &str) -> bool {
        self.path(name).exists()
    }

    fn mark(&mut self, m: &Mark) {
        if self.print_marks {
            println!("MARK {}", m.encode());
            let _ = io::stdout().flush();
        }
    }
}
