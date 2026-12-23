//! File work that has to survive a crash, a power cut or a full disk: worlds, restore points and
//! the sync folder all go through here.
//!
//! Two promises, kept by everything that changes a file:
//! - a file appears under its name whole or not at all (written beside it, then moved into place);
//! - what's written is on the disk before anything that depends on it is. Moving a file into place
//!   doesn't promise that by itself: after a power cut a file can be there with nothing in it.
//!
//! Every change is one numbered step in tests, which stop at each step in turn (a crash), lose
//! whatever wasn't flushed yet (a power cut), or refuse to give more room (a full disk). See
//! `faults`.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

/// A file being written beside where it belongs. Dropped before it's put in place, it's gone.
pub(crate) struct NewFile {
    writer: Option<BufWriter<File>>,
    temp: PathBuf,
}

impl NewFile {
    /// Starts writing at `temp` (in the same folder, or at least on the same drive, as where the
    /// file will go).
    pub fn create(temp: &Path) -> io::Result<Self> {
        step(Op::Grow, temp)?;
        let file = File::create(temp)?;
        note_written(temp);
        Ok(Self { writer: Some(BufWriter::with_capacity(1 << 16, file)), temp: temp.to_path_buf() })
    }

    /// Gives the file the time it had on the computer it came from.
    pub fn set_modified(&mut self, unix_ms: i64) {
        if unix_ms > 0
            && let Some(writer) = &mut self.writer
            && writer.flush().is_ok()
        {
            let _ = writer.get_ref().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_millis(unix_ms as u64));
        }
    }

    /// Makes sure all of it is on the disk, and leaves it where it was written.
    pub fn finish(mut self) -> io::Result<()> {
        self.settle()
    }

    fn settle(&mut self) -> io::Result<()> {
        if let Some(mut writer) = self.writer.take() {
            let flushed = writer.flush().and_then(|()| step(Op::Sync, &self.temp)).and_then(|()| flush(writer.get_ref()));
            if let Err(error) = flushed {
                drop(writer);
                let _ = remove_file(&self.temp);
                return Err(error);
            }
            note_flushed(&self.temp);
        }
        Ok(())
    }

    /// Moves it into place, replacing what was there.
    pub fn put(mut self, target: &Path) -> io::Result<()> {
        self.settle()?;
        rename(&self.temp, target).inspect_err(|_| {
            let _ = remove_file(&self.temp);
        })
    }
}

impl Write for NewFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let Some(writer) = &mut self.writer else { return Err(io::Error::other("already finished")) };
        if let Err(error) = step(Op::Grow, &self.temp) {
            // Stopped in the middle of a write: part of it got there.
            let _ = writer.write_all(&bytes[..bytes.len() / 2]);
            let _ = writer.flush();
            return Err(error);
        }
        writer.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.as_mut().map_or(Ok(()), |writer| writer.flush())
    }
}

impl Drop for NewFile {
    fn drop(&mut self) {
        if let Some(writer) = self.writer.take() {
            drop(writer);
            let _ = remove_file(&self.temp);
        }
    }
}

/// The name a file is written under before it's moved to `path`: the whole name kept, so two
/// files that differ only in their ending never share one.
pub(crate) fn beside(path: &Path, tag: &str) -> PathBuf {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!(".{name}.{tag}"))
}

/// Writes a whole file, or leaves what was there.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        create_dir_all(parent)?;
    }
    let mut file = NewFile::create(&beside(path, "new"))?;
    file.write_all(bytes)?;
    file.put(path)?;
    if let Some(parent) = path.parent() {
        sync_dir(parent)?;
    }
    Ok(())
}

/// Copies a file, flushed (where the drive can share the contents instead, it does).
pub(crate) fn copy(from: &Path, to: &Path) -> io::Result<u64> {
    step(Op::Grow, to)?;
    let written = fs::copy(from, to)?;
    // (The time comes along on some systems and not on others.)
    if let Ok(time) = fs::metadata(from).and_then(|meta| meta.modified())
        && let Ok(file) = File::options().write(true).open(to)
    {
        let _ = file.set_modified(time);
    }
    note_written(to);
    step(Op::Sync, to)?;
    // The copy keeps the original's permissions; a read-only one can't be opened for writing.
    flush(&File::open(to)?)?;
    note_flushed(to);
    Ok(written)
}

pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    step(Op::Move, to)?;
    note_before_rename(from, to);
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            // On Windows an antivirus or the indexer opens new files for a moment; let it finish.
            Err(error) if cfg!(windows) && tries < 5 && matches!(error.raw_os_error(), Some(5 | 32)) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(40 * tries));
            }
            done => return done,
        }
    }
}

/// Moves a file, also to another drive (part of a world can be a link to one): it's copied beside
/// its new place first then, so it still appears whole.
pub(crate) fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match rename(from, to) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            let temp = beside(to, "new");
            copy(from, &temp)?;
            rename(&temp, to)?;
            remove_file(from)
        }
        done => done,
    }
}

/// Removes a file; one that's already gone is fine.
pub(crate) fn remove_file(path: &Path) -> io::Result<()> {
    step(Op::Remove, path)?;
    note_before_remove(path);
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// Removes a folder and everything in it; one that's already gone is fine.
pub(crate) fn remove_dir_all(path: &Path) -> io::Result<()> {
    step(Op::Remove, path)?;
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

pub(crate) fn create_dir_all(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    step(Op::Grow, path)?;
    fs::create_dir_all(path)
}

/// Makes the names in a folder last: files moved in or removed stay so after a power cut.
/// (Windows keeps a journal of these by itself and has no way to ask.)
pub(crate) fn sync_dir(path: &Path) -> io::Result<()> {
    step(Op::Sync, path)?;
    #[cfg(unix)]
    match File::open(path) {
        Ok(dir) => flush(&dir)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    note_dir_flushed(path);
    Ok(())
}

/// Waits until everything flushed so far is really on the drive holding `near`, not only in the
/// drive's own memory: what comes next depends on it. One of these covers any number of files.
pub(crate) fn barrier(near: &Path) -> io::Result<()> {
    step(Op::Sync, near)?;
    // Everywhere but macOS, flushing a file already does this.
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        let dir = File::open(near)?;
        #[cfg(test)]
        if faults::pretend_flushes() {
            return Ok(());
        }
        // Some drives (network ones) can't promise it; the flushes already asked for the most
        // they'll do.
        unsafe { libc::fcntl(dir.as_raw_fd(), libc::F_FULLFSYNC) };
    }
    Ok(())
}

/// Hands a file to the drive. On macOS this is the quick kind (see `barrier`).
fn flush(file: &File) -> io::Result<()> {
    #[cfg(test)]
    if faults::pretend_flushes() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        if unsafe { libc::fsync(file.as_raw_fd()) } != 0 {
            let error = io::Error::last_os_error();
            // Drives that can't flush at all (some network shares) say so; that's as good as it gets.
            if !matches!(error.raw_os_error(), Some(libc::EINVAL | libc::ENOTSUP | libc::ENOSYS)) {
                return Err(error);
            }
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        match file.sync_data() {
            // Opened only for reading (a copy): Windows won't flush through that.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Ok(()),
            done => done,
        }
    }
}

/// Whether two paths are one file (on a drive that takes "A.txt" and "a.txt" for the same name,
/// or through a link).
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (fs::symlink_metadata(a), fs::symlink_metadata(b)) {
            (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        match (fs::canonicalize(a), fs::canonicalize(b)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }
}

/// Which contents a file holds, when others may hold the very same ones: files that answer alike
/// take their room on the drive once. Hard links do; on a Mac so do copies the system made without
/// copying the bytes, until one of them is changed. None for a file that's certainly alone.
pub(crate) fn contents_id(path: &Path, meta: &fs::Metadata) -> Option<(u64, u64)> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), clone_id(path).unwrap_or_else(|| meta.ino())))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
    }
    #[cfg(windows)]
    {
        let _ = meta;
        let info = winapi_util::file::information(winapi_util::Handle::from_path(path).ok()?).ok()?;
        (info.number_of_links() > 1).then(|| (info.volume_serial_number(), info.file_index()))
    }
}

/// How many names a file has.
pub(crate) fn names(path: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        fs::symlink_metadata(path).map_or(1, |meta| meta.nlink())
    }
    #[cfg(windows)]
    {
        winapi_util::Handle::from_path(path).and_then(winapi_util::file::information).map_or(1, |info| info.number_of_links())
    }
}

#[cfg(target_os = "macos")]
fn clone_id(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut wanted = libc::attrlist { bitmapcount: libc::ATTR_BIT_MAP_COUNT, reserved: 0, commonattr: 0, volattr: 0, dirattr: 0, fileattr: 0, forkattr: libc::ATTR_CMNEXT_CLONEID };
    // The answer's length, then the id.
    let mut answer = [0u8; 12];
    // SAFETY: the path ends in a zero, and the answer's size is what's passed for it.
    let status = unsafe {
        libc::getattrlist(path.as_ptr(), (&raw mut wanted).cast(), answer.as_mut_ptr().cast(), answer.len(), libc::FSOPT_ATTR_CMN_EXTENDED | libc::FSOPT_NOFOLLOW as u32)
    };
    let length = u32::from_ne_bytes(answer[..4].try_into().ok()?);
    (status == 0 && length as usize == answer.len()).then(|| u64::from_ne_bytes(answer[4..].try_into().unwrap_or_default())).filter(|id| *id != 0)
}
/// Makes `target` another name for `source`'s contents (replacing what was there), so the two take
/// their room once. Fails on drives that can't, and leaves `target` as it was.
pub(crate) fn link_over(source: &Path, target: &Path) -> io::Result<()> {
    let temp = beside(target, "link");
    let _ = fs::remove_file(&temp);
    fs::hard_link(source, &temp)?;
    // (Renaming a name onto another name of the same file does nothing and leaves both.)
    let moved = rename(&temp, target);
    let _ = fs::remove_file(&temp);
    moved
}

/// Copies a file to a place that may already hold one. Never written into: what's there may be
/// another name for a file somewhere else (see `share`), which has to stay as it is.
pub(crate) fn copy_over(from: &Path, to: &Path) -> io::Result<u64> {
    let temp = beside(to, "copy");
    let copied = fs::copy(from, &temp).and_then(|size| rename(&temp, to).map(|()| size));
    if copied.is_err() {
        let _ = fs::remove_file(&temp);
    }
    copied
}

/// Whether an error means there's no room left (on the disk, or in the quota of whoever's folder
/// it is).
pub(crate) fn is_full(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded | io::ErrorKind::FileTooLarge)
        // Windows: disk full, handle disk full, and a cloud folder's own quota.
        || (cfg!(windows) && matches!(error.raw_os_error(), Some(112 | 39 | 1295 | 389)))
}

/// Whether an error means a cloud app has the file but couldn't bring it now (it's offline, or
/// not running): worth waiting for, not a failure.
pub(crate) fn is_cloud_away(error: &io::Error) -> bool {
    if matches!(error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::Deadlock | io::ErrorKind::NetworkUnreachable | io::ErrorKind::HostUnreachable) {
        return true;
    }
    match error.raw_os_error() {
        // The cloud file errors (ERROR_CLOUD_FILE_*), from "provider isn't running" on.
        Some(code) if cfg!(windows) => (358..=404).contains(&code) || code == 426 || code == 475 || code == 476,
        // What macOS answers when a file in the cloud can't be fetched right now.
        #[cfg(unix)]
        Some(code) => code == libc::EDEADLK || code == libc::ETIMEDOUT || code == libc::EAGAIN,
        _ => false,
    }
}

// ── What tests do to it ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    /// Needs room: a new file, more in a file, a new folder.
    Grow,
    Move,
    Remove,
    Sync,
}

#[cfg(not(test))]
#[inline(always)]
fn step(_op: Op, _path: &Path) -> io::Result<()> {
    Ok(())
}
#[cfg(not(test))]
fn note_written(_path: &Path) {}
#[cfg(not(test))]
fn note_flushed(_path: &Path) {}
#[cfg(not(test))]
fn note_dir_flushed(_path: &Path) {}
#[cfg(not(test))]
fn note_before_rename(_from: &Path, _to: &Path) {}
#[cfg(not(test))]
fn note_before_remove(_path: &Path) {}

#[cfg(test)]
use faults::{note_before_remove, note_before_rename, note_dir_flushed, note_flushed, note_written, step};

/// Breaking things on purpose. A test runs some work once to count its steps, then again for each
/// step with the trouble starting there, and checks nothing was lost.
#[cfg(test)]
pub(crate) mod faults {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashSet;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Trouble {
        /// Nothing goes wrong; steps are only counted.
        None,
        /// The program stops at the step: nothing after it happens.
        Crash,
        /// The power goes at the step: like a crash, and whatever wasn't flushed is lost. Files
        /// written but not flushed are there with nothing in them; with `names`, files moved or
        /// removed in a folder that wasn't flushed are back where they were, too.
        PowerCut { names: bool },
        /// From the step on there's no more room on the disk.
        Full,
    }

    enum Undo {
        Rename { from: PathBuf, to: PathBuf, was: Option<Vec<u8>> },
        Remove { path: PathBuf, was: Vec<u8> },
    }

    impl Undo {
        fn folder(&self) -> Option<&Path> {
            match self {
                Self::Rename { to, .. } => to.parent(),
                Self::Remove { path, .. } => path.parent(),
            }
        }
    }

    /// Tests keep track of what was flushed themselves (`note_flushed`), and nothing they could
    /// see depends on the drive really doing it, which takes most of their time. With
    /// WISP_TEST_FLUSH set, it's done for real.
    pub(super) fn pretend_flushes() -> bool {
        static REAL: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("WISP_TEST_FLUSH").is_some());
        !*REAL
    }

    struct Plan {
        trouble: Trouble,
        at: u64,
        count: u64,
        over: bool,
        unflushed: HashSet<PathBuf>,
        undo: Vec<Undo>,
        only: Option<PathBuf>,
        trail: Vec<String>,
    }

    thread_local! {
        static PLAN: RefCell<Option<Plan>> = const { RefCell::new(None) };
    }

    /// What happened while trouble was on.
    pub struct Outcome<T> {
        pub result: T,
        /// How many steps were taken (or tried).
        pub steps: u64,
        /// Whether the trouble was reached.
        pub reached: bool,
        /// The last few steps before it, for saying where a test failed.
        pub trail: String,
    }

    /// Runs `work` with `trouble` starting at step `at` (from 1). With `only`, just steps under
    /// that folder count and can fail: one drive filling up while another has room.
    pub fn with<T>(trouble: Trouble, at: u64, only: Option<&Path>, work: impl FnOnce() -> T) -> Outcome<T> {
        PLAN.with(|plan| *plan.borrow_mut() = Some(Plan { trouble, at, count: 0, over: false, unflushed: HashSet::new(), undo: Vec::new(), only: only.map(Path::to_path_buf), trail: Vec::new() }));
        let result = work();
        let plan = PLAN.with(|plan| plan.borrow_mut().take()).expect("set above");
        let from = plan.trail.len().saturating_sub(4);
        Outcome { result, steps: plan.count, reached: plan.over, trail: plan.trail[from..].join(" | ") }
    }

    fn stopped() -> io::Error {
        io::Error::other("the test stopped it here")
    }

    pub(super) fn step(op: Op, path: &Path) -> io::Result<()> {
        PLAN.with(|plan| {
            let mut plan = plan.borrow_mut();
            let Some(plan) = plan.as_mut() else { return Ok(()) };
            if plan.over && plan.trouble != Trouble::Full {
                return Err(stopped());
            }
            if plan.only.as_ref().is_some_and(|only| !path.starts_with(only)) {
                return Ok(());
            }
            plan.count += 1;
            if !plan.over {
                plan.trail.push(format!("{op:?} {}", path.components().rev().take(3).collect::<Vec<_>>().into_iter().rev().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")));
            }
            if plan.at == plan.count && plan.trouble != Trouble::None {
                plan.over = true;
                if let Trouble::PowerCut { names } = plan.trouble {
                    lose(plan, names);
                }
            }
            match plan.trouble {
                Trouble::Full if plan.over && op == Op::Grow => Err(io::Error::from(io::ErrorKind::StorageFull)),
                Trouble::Crash | Trouble::PowerCut { .. } if plan.over => Err(stopped()),
                _ => Ok(()),
            }
        })
    }

    /// The power went: what was never flushed is lost.
    fn lose(plan: &mut Plan, names: bool) {
        for path in plan.unflushed.drain() {
            if path.is_file() {
                let _ = File::create(&path);
            }
        }
        for undo in plan.undo.drain(..).rev() {
            if !names {
                continue;
            }
            match undo {
                Undo::Rename { from, to, was } => {
                    if to.is_file() {
                        let _ = fs::rename(&to, &from);
                    }
                    if let Some(was) = was {
                        let _ = fs::write(&to, was);
                    }
                }
                Undo::Remove { path, was } => {
                    if let Some(parent) = path.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let _ = fs::write(&path, was);
                }
            }
        }
    }

    fn change(act: impl FnOnce(&mut Plan)) {
        PLAN.with(|plan| {
            if let Some(plan) = plan.borrow_mut().as_mut()
                && matches!(plan.trouble, Trouble::PowerCut { .. })
                && !plan.over
            {
                act(plan);
            }
        });
    }

    pub(super) fn note_written(path: &Path) {
        change(|plan| {
            plan.unflushed.insert(path.to_path_buf());
        });
    }

    pub(super) fn note_flushed(path: &Path) {
        change(|plan| {
            plan.unflushed.remove(path);
        });
    }

    pub(super) fn note_dir_flushed(path: &Path) {
        change(|plan| plan.undo.retain(|undo| undo.folder() != Some(path)));
    }

    pub(super) fn note_before_rename(from: &Path, to: &Path) {
        change(|plan| {
            if plan.unflushed.remove(from) {
                plan.unflushed.insert(to.to_path_buf());
            } else {
                plan.unflushed.remove(to);
            }
            if from.is_file() {
                plan.undo.push(Undo::Rename { from: from.to_path_buf(), to: to.to_path_buf(), was: fs::read(to).ok() });
            }
        });
    }

    pub(super) fn note_before_remove(path: &Path) {
        change(|plan| {
            plan.unflushed.remove(path);
            if let Ok(was) = fs::read(path) {
                plan.undo.push(Undo::Remove { path: path.to_path_buf(), was });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::faults::{Trouble, with};
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-disk-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_is_replaced_whole_or_not_at_all() {
        let dir = temp("whole");
        let path = dir.join("state.json");
        let steps = {
            fs::write(&path, b"before").unwrap();
            with(Trouble::None, 0, None, || write(&path, b"after, and longer").unwrap()).steps
        };
        assert!(steps >= 5, "{steps}");
        for trouble in [Trouble::Crash, Trouble::PowerCut { names: false }, Trouble::PowerCut { names: true }, Trouble::Full] {
            for at in 1..=steps {
                fs::write(&path, b"before").unwrap();
                let outcome = with(trouble, at, None, || write(&path, b"after, and longer"));
                let now = fs::read(&path).unwrap();
                assert!(now == b"before" || now == b"after, and longer", "{trouble:?} at {at}: {:?} after {}", String::from_utf8_lossy(&now), outcome.trail);
                if outcome.result.is_ok() {
                    assert_eq!(now, b"after, and longer", "{trouble:?} at {at} said it was written");
                }
            }
        }
        // Nothing half-written is left lying about when the disk was only full.
        let _ = with(Trouble::Full, 2, None, || write(&path, b"no room"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    /// The power cut the tests act out really loses what a careless write would lose.
    #[test]
    fn a_power_cut_empties_what_was_never_flushed() {
        let dir = temp("careless");
        let path = dir.join("world.dat");
        let outcome = with(Trouble::PowerCut { names: false }, 4, None, || {
            let temp = beside(&path, "new");
            let mut file = NewFile::create(&temp)?;
            file.write_all(b"never flushed")?;
            file.flush()?;
            file.writer = None;
            rename(&temp, &path)?;
            remove_file(&dir.join("anything"))
        });
        assert!(outcome.reached);
        assert_eq!(fs::read(&path).unwrap(), b"");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_beside_a_file_never_clash() {
        assert_ne!(beside(Path::new("w/a.dat"), "new"), beside(Path::new("w/a.json"), "new"));
        assert_eq!(beside(Path::new("w/a.dat"), "new"), Path::new("w/.a.dat.new"));
    }
}
