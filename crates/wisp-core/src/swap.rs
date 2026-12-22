//! Changing a folder in one go: a world or an instance goes from one version to the next without
//! ever being left in between.
//!
//! 1. Every new file is written first, whole and flushed, in a waiting folder beside the target.
//!    Running out of room, or a crash, here leaves the target exactly as it was.
//! 2. A small plan is written down: which waiting file goes where, and what goes away.
//! 3. The files are moved into place. That takes no room and hardly any time.
//!
//! If Wisp stops during step 3 (a crash, a power cut), the plan is still there, and `recover`
//! finishes it the next time, before anything reads the folder. Finishing twice does no harm.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::disk::{self, NewFile};

/// Where swaps wait, inside the folder that holds the target (so moving is only a rename).
/// Minecraft ignores it: it has no level.dat.
const WAITING: &str = ".wisp-swap";
const PLAN: &str = "plan.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plan {
    /// The folder being changed, relative to the one the waiting folder is in ("" for that one).
    target: String,
    /// Waiting files (by number) and where each goes in the target.
    moves: Vec<(u32, String)>,
    removals: Vec<String>,
    /// Where files that are replaced or removed are moved instead of being deleted, relative to
    /// the target.
    #[serde(default)]
    keep: Option<String>,
    /// Files whose old contents needn't be kept even then.
    #[serde(default)]
    spare: BTreeSet<String>,
    /// What this is, for saying so if it can't be finished.
    #[serde(default)]
    label: String,
}

/// Waiting folders being used right now. `recover` is for what a crash left behind, so it leaves
/// these alone.
static IN_USE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// A waiting folder. Dropped, it's gone, unless a change has begun and still has to be finished.
pub(crate) struct Waiting {
    base: PathBuf,
    path: PathBuf,
}

impl Waiting {
    /// An empty one in `base`. Something else using one of the same name is an error: it's
    /// already changing the same thing.
    pub fn new(base: &Path, name: &str) -> io::Result<Self> {
        let path = base.join(WAITING).join(waiting_name(name));
        if !IN_USE.lock().unwrap_or_else(PoisonError::into_inner).insert(path.clone()) {
            return Err(io::Error::new(io::ErrorKind::ResourceBusy, "it's being updated right now"));
        }
        // From here on, dropping it lets go of the name.
        let waiting = Self { base: base.to_path_buf(), path };
        if waiting.path.join(PLAN).is_file() {
            finish(base, &waiting.path)?;
        }
        disk::remove_dir_all(&waiting.path)?;
        disk::create_dir_all(&waiting.path)?;
        hide(&base.join(WAITING));
        Ok(waiting)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if !self.path.join(PLAN).is_file() {
            let _ = disk::remove_dir_all(&self.path);
            let _ = std::fs::remove_dir(self.base.join(WAITING));
        }
        IN_USE.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.path);
    }
}

/// A change being prepared.
pub(crate) struct Swap {
    waiting: Waiting,
    plan: Plan,
}

/// A path from a manifest, as a path to join, refusing anything that would step outside (or that
/// this system can't have as a file name).
pub(crate) fn plain_path(relative: &str) -> io::Result<&Path> {
    let path = Path::new(relative);
    let plain = !relative.is_empty() && path.components().all(|part| matches!(part, Component::Normal(_))) && !relative.contains('\0');
    if !plain {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("a file has an odd path: {relative}")));
    }
    if cfg!(windows) && !relative.split('/').all(windows_can_name) {
        return Err(io::Error::new(io::ErrorKind::InvalidFilename, format!("Windows can't have a file called {relative}")));
    }
    Ok(path)
}

/// Whether Windows allows a file or folder of this name.
pub(crate) fn windows_can_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit() && !stem.ends_with('0'));
    !name.is_empty() && !reserved && !name.ends_with(['.', ' ']) && !name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c))
}

fn waiting_name(name: &str) -> String {
    let safe: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(80).collect();
    if safe.is_empty() { "swap".into() } else { safe }
}

impl Swap {
    /// Prepares to change `base/target`. `name` tells this swap from others in the same folder.
    /// One of the same name that was cut off before it began moving files is cleared away; one
    /// that had begun must be finished first (see `recover`).
    pub fn new(base: &Path, target: &str, name: &str, label: &str) -> io::Result<Self> {
        if !target.is_empty() {
            plain_path(target)?;
        }
        Ok(Self {
            waiting: Waiting::new(base, name)?,
            plan: Plan { target: target.to_string(), moves: Vec::new(), removals: Vec::new(), keep: None, spare: BTreeSet::new(), label: label.to_string() },
        })
    }

    /// Files that are replaced or removed go to this folder in the target rather than away.
    pub fn keep_replaced_in(&mut self, folder: String) {
        self.plan.keep = Some(folder);
    }

    /// What was at `relative` can be had again some other way, so it isn't kept.
    pub fn no_need_to_keep(&mut self, relative: &str) {
        self.plan.spare.insert(relative.to_string());
    }

    /// Where to write the new contents of `relative` (whole and flushed: see `disk`). It counts
    /// once `put` is called with the same number.
    pub fn waiting_file(&self) -> (u32, PathBuf) {
        let number = self.plan.moves.len() as u32;
        (number, self.waiting.path.join(number.to_string()))
    }

    /// The waiting file `number` becomes `relative`.
    pub fn put(&mut self, number: u32, relative: &str) -> io::Result<()> {
        plain_path(relative)?;
        self.plan.moves.push((number, relative.to_string()));
        Ok(())
    }

    /// Puts `bytes` at `relative`.
    pub fn put_bytes(&mut self, relative: &str, bytes: &[u8]) -> io::Result<()> {
        let (number, path) = self.waiting_file();
        let mut file = NewFile::create(&path)?;
        file.write_all(bytes)?;
        file.finish()?;
        self.put(number, relative)
    }

    pub fn remove(&mut self, relative: &str) -> io::Result<()> {
        plain_path(relative)?;
        self.plan.removals.push(relative.to_string());
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.plan.moves.is_empty() && self.plan.removals.is_empty()
    }

    /// Makes the change. An error before the plan is down means nothing changed; after that, it
    /// will be finished later.
    pub fn commit(self) -> io::Result<()> {
        if self.is_empty() {
            return Ok(());
        }
        let (base, waiting) = (&self.waiting.base, &self.waiting.path);
        let ready = || -> io::Result<()> {
            // The waiting files are on the disk before the plan says to use them.
            disk::sync_dir(waiting)?;
            disk::barrier(waiting)?;
            disk::write(&waiting.join(PLAN), &serde_json::to_vec(&self.plan).map_err(io::Error::other)?)?;
            disk::sync_dir(&base.join(WAITING))?;
            disk::sync_dir(base)?;
            disk::barrier(waiting)
        };
        if let Err(error) = ready() {
            // Without its plan, what's left can't be mistaken for one to finish.
            let _ = disk::remove_file(&waiting.join(PLAN));
            return Err(error);
        }
        finish(base, waiting)
    }
}

/// Carries out a plan that's written down, from wherever it had got to.
fn finish(base: &Path, waiting: &Path) -> io::Result<()> {
    let plan: Plan = match std::fs::read(waiting.join(PLAN)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, format!("an update to {} was cut off and its plan can't be read: {error}", base.display())))?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let target = if plan.target.is_empty() { base.to_path_buf() } else { base.join(plain_path(&plan.target)?) };
    let keep = match &plan.keep {
        Some(folder) => Some(target.join(plain_path(folder)?)),
        None => None,
    };
    disk::create_dir_all(&target)?;
    let mut touched = std::collections::BTreeSet::new();
    let mut touch = |path: &Path| {
        if let Some(parent) = path.parent() {
            touched.insert(parent.to_path_buf());
        }
    };
    let set_aside = |path: &Path, relative: &str| -> io::Result<()> {
        if let Some(keep) = keep.as_ref().filter(|_| !plan.spare.contains(relative)) {
            let kept = keep.join(plain_path(relative)?);
            if !kept.exists() {
                if let Some(parent) = kept.parent() {
                    disk::create_dir_all(parent)?;
                }
                disk::move_file(path, &kept)?;
                if let Some(parent) = kept.parent() {
                    disk::sync_dir(parent)?;
                }
                return Ok(());
            }
        }
        disk::remove_file(path)
    };

    for relative in &plan.removals {
        let path = target.join(plain_path(relative)?);
        // On a drive where "Pack.zip" and "pack.zip" are one name, taking the old spelling away
        // would take the new file with it: that one is replaced below, not removed.
        let replaced = plan.moves.iter().any(|(_, to)| to.eq_ignore_ascii_case(relative) || to.to_lowercase() == relative.to_lowercase());
        if replaced && plan.moves.iter().any(|(_, to)| disk::same_file(&target.join(to), &path)) {
            continue;
        }
        if std::fs::symlink_metadata(&path).is_ok_and(|meta| !meta.is_dir()) {
            set_aside(&path, relative)?;
            touch(&path);
        }
    }
    for (number, relative) in &plan.moves {
        let from = waiting.join(number.to_string());
        if !from.is_file() {
            continue; // Already moved, before it was cut off.
        }
        let to = target.join(plain_path(relative)?);
        if let Some(parent) = to.parent() {
            clear_the_way(&target, parent)?;
            disk::create_dir_all(parent)?;
        }
        match std::fs::symlink_metadata(&to) {
            // A folder where the file goes: its files were removed above, so it's empty.
            Ok(meta) if meta.is_dir() => remove_empty_tree(&to)?,
            Ok(_) if keep.is_some() => set_aside(&to, relative)?,
            // The old name may be spelled differently (Pack.zip for pack.zip), and moving a file
            // over it would keep the old spelling.
            Ok(_) if !spelled_so(&to) => disk::remove_file(&to)?,
            _ => {}
        }
        disk::move_file(&from, &to)?;
        touch(&to);
    }
    for folder in touched {
        disk::sync_dir(&folder)?;
    }
    disk::barrier(&target)?;
    // Only now is there nothing left to finish.
    disk::remove_file(&waiting.join(PLAN))?;
    let _ = disk::remove_dir_all(waiting);
    let _ = std::fs::remove_dir(base.join(WAITING));
    Ok(())
}

/// Removes a file standing where a folder on the way to a new file must be (it was one of the
/// plan's removals; on the second time round it's already gone).
fn clear_the_way(target: &Path, parent: &Path) -> io::Result<()> {
    let mut at = target.to_path_buf();
    if let Ok(rest) = parent.strip_prefix(target) {
        for part in rest.components() {
            at.push(part);
            if std::fs::symlink_metadata(&at).is_ok_and(|meta| meta.is_file()) {
                disk::remove_file(&at)?;
            }
        }
    }
    Ok(())
}

fn remove_empty_tree(dir: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            remove_empty_tree(&entry.path())?;
        } else {
            return Err(io::Error::other(format!("{} is in the way", entry.path().display())));
        }
    }
    std::fs::remove_dir(dir)
}

/// Whether the file at `path` is spelled exactly that way on the disk.
fn spelled_so(path: &Path) -> bool {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return true };
    std::fs::read_dir(parent).is_ok_and(|entries| entries.flatten().any(|entry| entry.file_name() == name))
}

/// Finishes every change under `base` that was cut off, and clears away ones that never got as
/// far as moving anything. Returns what it finished. Errors name what can't be finished yet (a
/// file another program holds open, usually): the folder must not be used until it is.
pub(crate) fn recover(base: &Path) -> Result<Vec<String>, Vec<(String, io::Error)>> {
    let mut finished = Vec::new();
    let mut stuck = Vec::new();
    let root = base.join(WAITING);
    let Ok(entries) = std::fs::read_dir(&root) else { return Ok(finished) };
    for entry in entries.flatten() {
        let waiting = entry.path();
        if IN_USE.lock().unwrap_or_else(PoisonError::into_inner).contains(&waiting) {
            continue;
        }
        let plan = waiting.join(PLAN);
        if !plan.is_file() {
            let _ = disk::remove_dir_all(&waiting);
            continue;
        }
        let label = std::fs::read(&plan).ok().and_then(|bytes| serde_json::from_slice::<Plan>(&bytes).ok()).map(|plan| plan.label).unwrap_or_default();
        match finish(base, &waiting) {
            Ok(()) => finished.push(label),
            Err(error) => stuck.push((label, error)),
        }
    }
    let _ = std::fs::remove_dir(&root);
    if stuck.is_empty() { Ok(finished) } else { Err(stuck) }
}

/// Whether a change under `base` was cut off and is still to be finished (cheap: for asking
/// before every launch).
pub(crate) fn unfinished(base: &Path) -> bool {
    std::fs::read_dir(base.join(WAITING)).is_ok_and(|entries| {
        entries.flatten().any(|entry| entry.path().join(PLAN).is_file() && !IN_USE.lock().unwrap_or_else(PoisonError::into_inner).contains(&entry.path()))
    })
}

/// The dot hides the waiting folder everywhere but on Windows, which needs telling.
fn hide(_folder: &Path) {
    #[cfg(windows)]
    {
        let _ = crate::device::quiet_command("attrib").arg("+h").arg(_folder).status();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::disk::faults::{Trouble, with};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-swap-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn fill(dir: &Path, files: &[(&str, &str)]) {
        let _ = std::fs::remove_dir_all(dir);
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    fn read(dir: &Path) -> BTreeMap<String, String> {
        fn walk(root: &Path, dir: &Path, found: &mut BTreeMap<String, String>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, found);
                } else {
                    found.insert(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        let mut found = BTreeMap::new();
        walk(dir, dir, &mut found);
        found
    }

    const BEFORE: &[(&str, &str)] = &[("level.dat", "old level"), ("region/r.0.0.mca", "old region"), ("region/r.9.9.mca", "gone soon"), ("data/raids", "a file, later a folder"), ("same.txt", "same")];
    const AFTER: &[(&str, &str)] = &[("level.dat", "new level"), ("region/r.0.0.mca", "new region"), ("region/r.1.0.mca", "added"), ("data/raids/one.dat", "a folder now"), ("same.txt", "same")];

    fn change(saves: &Path) -> io::Result<()> {
        let mut swap = Swap::new(saves, "Home", "w-1", "Home")?;
        for (path, text) in AFTER.iter().filter(|(path, _)| *path != "same.txt") {
            swap.put_bytes(path, text.as_bytes())?;
        }
        swap.remove("region/r.9.9.mca")?;
        swap.remove("data/raids")?;
        swap.commit()
    }

    fn map(files: &[(&str, &str)]) -> BTreeMap<String, String> {
        files.iter().map(|(path, text)| (path.to_string(), text.to_string())).collect()
    }

    #[test]
    fn stopping_at_any_step_leaves_the_old_version_or_the_new_one() {
        let saves = temp("any-step");
        let world = saves.join("Home");
        fill(&world, BEFORE);
        let steps = with(Trouble::None, 0, None, || change(&saves).unwrap()).steps;
        assert_eq!(read(&world), map(AFTER));
        assert!(steps > 30, "{steps}");
        let (mut old, mut new) = (0, 0);
        for trouble in [Trouble::Crash, Trouble::PowerCut { names: false }, Trouble::PowerCut { names: true }, Trouble::Full] {
            for at in 1..=steps {
                let _ = std::fs::remove_dir_all(&saves);
                fill(&world, BEFORE);
                let outcome = with(trouble, at, None, || change(&saves));
                // Wisp starts again (or, with a full disk, carries on without more room).
                recover(&saves).unwrap();
                let now = read(&world);
                if now == map(BEFORE) {
                    old += 1;
                    assert!(outcome.result.is_err(), "{trouble:?} at {at} claimed to be done");
                } else {
                    assert_eq!(now, map(AFTER), "{trouble:?} at step {at} of {steps}, after {}", outcome.trail);
                    new += 1;
                }
                assert!(!saves.join(WAITING).exists(), "{trouble:?} at {at} left the waiting folder");
            }
        }
        assert!(old > 0 && new > 0);

        // Stopped again while finishing, at every step of that too.
        for first in 1..=steps {
            for second in 1..=steps {
                let _ = std::fs::remove_dir_all(&saves);
                fill(&world, BEFORE);
                let _ = with(Trouble::PowerCut { names: true }, first, None, || change(&saves));
                let again = with(Trouble::PowerCut { names: true }, second, None, || recover(&saves).is_ok());
                recover(&saves).unwrap();
                let now = read(&world);
                assert!(now == map(BEFORE) || now == map(AFTER), "cut at {first}, then at {second}: {now:?}");
                if !again.reached {
                    break;
                }
            }
        }
        std::fs::remove_dir_all(saves).unwrap();
    }

    #[test]
    fn once_files_start_moving_a_full_disk_doesnt_matter() {
        let saves = temp("full");
        let world = saves.join("Home");
        fill(&world, BEFORE);
        let steps = with(Trouble::None, 0, None, || change(&saves).unwrap()).steps;
        for at in 1..=steps {
            let _ = std::fs::remove_dir_all(&saves);
            fill(&world, BEFORE);
            let outcome = with(Trouble::Full, at, None, || change(&saves));
            let now = read(&world);
            match outcome.result {
                Ok(()) => assert_eq!(now, map(AFTER)),
                // New folders may still need making once it's moving; then it's finished later.
                Err(_) if unfinished(&saves) => {}
                Err(_) => assert_eq!(now, map(BEFORE), "full at {at}"),
            }
        }
        std::fs::remove_dir_all(saves).unwrap();
    }

    #[test]
    fn replaced_files_can_be_kept() {
        let base = temp("keep");
        fill(&base, &[("game/mods/a.jar", "old a"), ("game/mods/b.jar", "b"), ("game/options.txt", "fov:1")]);
        let run = || -> io::Result<()> {
            let mut swap = Swap::new(&base, "", "i-1", "Survival")?;
            swap.keep_replaced_in("replaced/1".into());
            swap.put_bytes("game/mods/a.jar", b"new a")?;
            swap.remove("game/mods/b.jar")?;
            swap.commit()
        };
        let steps = with(Trouble::None, 0, None, || run().unwrap()).steps;
        let done = map(&[("game/mods/a.jar", "new a"), ("game/options.txt", "fov:1"), ("replaced/1/game/mods/a.jar", "old a"), ("replaced/1/game/mods/b.jar", "b")]);
        assert_eq!(read(&base), done);
        for at in 1..=steps {
            fill(&base, &[("game/mods/a.jar", "old a"), ("game/mods/b.jar", "b"), ("game/options.txt", "fov:1")]);
            let _ = with(Trouble::PowerCut { names: true }, at, None, run);
            recover(&base).unwrap();
            let now = read(&base);
            assert!(now == done || now == map(&[("game/mods/a.jar", "old a"), ("game/mods/b.jar", "b"), ("game/options.txt", "fov:1")]), "at {at}: {now:?}");
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    /// Pack.zip becomes pack.zip. On most Macs and Windows those are one name.
    #[test]
    fn a_name_that_only_changes_its_capitals_survives() {
        let base = temp("capitals");
        fill(&base, &[("w/Pack.zip", "old")]);
        let run = || -> io::Result<()> {
            let mut swap = Swap::new(&base, "w", "x", "w")?;
            swap.put_bytes("pack.zip", b"new")?;
            swap.remove("Pack.zip")?;
            swap.commit()
        };
        let steps = with(Trouble::None, 0, None, || run().unwrap()).steps;
        assert_eq!(read(&base.join("w")), map(&[("pack.zip", "new")]));
        for at in 1..=steps {
            fill(&base, &[("w/Pack.zip", "old")]);
            let _ = with(Trouble::PowerCut { names: true }, at, None, run);
            recover(&base).unwrap();
            let now = read(&base.join("w"));
            assert!(now == map(&[("pack.zip", "new")]) || now == map(&[("Pack.zip", "old")]), "at {at}: {now:?}");
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn nothing_steps_outside_the_folder() {
        let base = temp("outside");
        std::fs::create_dir_all(&base).unwrap();
        assert!(Swap::new(&base, "../elsewhere", "x", "").is_err());
        let mut swap = Swap::new(&base, "w", "../../x", "").unwrap();
        assert!(swap.waiting.path.starts_with(&base));
        assert!(swap.put_bytes("../../etc/passwd", b"x").is_err());
        assert!(swap.remove("/etc/passwd").is_err());
        drop(swap);
        assert!(!base.join(WAITING).exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn two_changes_to_one_thing_dont_mix() {
        let base = temp("twice");
        fill(&base, &[("w/a", "old")]);
        let mut first = Swap::new(&base, "w", "x", "w").unwrap();
        first.put_bytes("a", b"first").unwrap();
        assert_eq!(Swap::new(&base, "w", "x", "w").err().unwrap().kind(), io::ErrorKind::ResourceBusy);
        // Clearing up after crashes leaves one that's still going alone.
        assert!(recover(&base).unwrap().is_empty());
        first.commit().unwrap();
        assert_eq!(std::fs::read(base.join("w/a")).unwrap(), b"first");
        drop(Swap::new(&base, "w", "x", "w").unwrap());
        assert!(!base.join(WAITING).exists());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn knows_what_windows_cant_name() {
        for fine in ["level.dat", "r.0.-1.mca", "New World (2)", "console.log", "com10.txt", "Привет"] {
            assert!(windows_can_name(fine), "{fine}");
        }
        for bad in ["What?", "a:b", "nul", "NUL.txt", "com1.dat", "ends.", "ends ", "back\\slash", ""] {
            assert!(!windows_can_name(bad), "{bad}");
        }
    }
}
