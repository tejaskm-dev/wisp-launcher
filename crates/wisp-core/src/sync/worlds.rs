//! Moving one world each way. Worlds go through the restore point store: sending one sends a
//! restore point of it, and one that comes here is checked and laid out completely before the
//! world is touched, with what was here kept as a restore point first.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::SyncError;
use super::remote::{Commit, ItemKind, Notes, Remote, RemoteError, sha1_hex};
use crate::snapshots::{FileEntry, Gathering, NewSnapshot, SnapshotError, SnapshotReason, Snapshots, worth_keeping};
use crate::swap::plain_path;

/// The full file list of a synced world, stored as an object.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorldManifest {
    pub files: Vec<FileEntry>,
    #[serde(flatten)]
    pub notes: Notes,
}

/// What a world holds, ignoring file times: equal for identical worlds on any computer.
pub fn content_hash(files: &[FileEntry]) -> String {
    let mut text = String::new();
    for file in files {
        text.push_str(&file.path);
        text.push('\0');
        text.push_str(&file.hash);
        text.push('\n');
    }
    sha1_hex(text.as_bytes())
}

/// A world's key in the sync folder: its instance and its folder name (hashed, since folder
/// names can hold characters some cloud services refuse).
pub fn world_key(instance_sync: &str, folder: &str) -> String {
    format!("w-{instance_sync}-{}", &sha1_hex(folder.as_bytes())[..16])
}

/// When a world was last played, going by its own level.dat (the game writes it on every save).
pub fn played(files: &[FileEntry]) -> Option<i64> {
    files.iter().find(|file| file.path == "level.dat").map(|file| file.modified)
}

/// A world on this computer, and everything needed to name it in the sync folder.
pub struct World<'a> {
    pub key: &'a str,
    /// The instance's id on this computer.
    pub instance_id: &'a str,
    /// The instance's id everywhere.
    pub instance_sync: &'a str,
    /// Its folder here.
    pub folder: &'a str,
    /// Its folder name in the cloud, usually the same.
    pub cloud_name: &'a str,
    pub dir: &'a Path,
    pub name: &'a str,
}

pub struct Who<'a> {
    pub device: &'a str,
    pub device_name: &'a str,
    pub now: i64,
}

/// A version ready to be named in the folder: everything it needs is in there.
pub struct Sending {
    pub commit: Commit,
    /// Its manifest, byte for byte.
    pub manifest: Vec<u8>,
}

/// Puts everything a world's version needs in the folder: the world as it is now, on top of
/// `parents`. `already` are contents known to be there (the version it's based on has them).
#[allow(clippy::too_many_arguments)]
pub fn prepare_upload(remote: &Remote, snapshots: &Snapshots, world: &World, parents: Vec<String>, notes: Notes, already: &HashSet<String>, who: &Who, progress: &dyn Fn(u64, u64) -> Result<(), SyncError>) -> Result<Sending, SyncError> {
    let (_, files) = snapshots.current(
        world.dir,
        NewSnapshot { instance_id: world.instance_id, world: world.folder, name: world.name, reason: SnapshotReason::Sync, label: None, now: who.now },
    )?;
    let mut seen = HashSet::new();
    let needed: Vec<&FileEntry> = files
        .iter()
        .filter(|file| seen.insert(file.hash.as_str()))
        .filter(|file| if already.contains(&file.hash) { !remote.has(&file.hash) } else { !remote.has_whole(&file.hash, file.size) })
        .collect();
    let total: u64 = needed.iter().map(|file| file.size).sum();
    let mut done = 0;
    progress(0, total)?;
    for file in needed {
        if !remote.put_compressed(&file.hash, &snapshots.object_file(&file.hash)).map_err(SyncError::folder)? {
            // What's in the store went bad (a failing disk): the world itself still has it.
            snapshots.forget_object(&file.hash);
            if !remote.put_file(&file.hash, &world.dir.join(plain_path(&file.path)?)).map_err(SyncError::folder)? {
                return Err(SyncError::Changing);
            }
        }
        done += file.size;
        progress(done, total)?;
    }
    let notes = Notes { played: played(&files), seed: crate::worlds::seed(world.dir), ..notes };
    let content = content_hash(&files);
    let (count, bytes) = (files.len() as u32, files.iter().map(|file| file.size).sum());
    let manifest = serde_json::to_vec(&WorldManifest { files, notes }).map_err(std::io::Error::other)?;
    let commit = Commit {
        id: String::new(),
        item: world.key.to_string(),
        kind: ItemKind::World,
        parents,
        device: who.device.to_string(),
        device_name: who.device_name.to_string(),
        at: who.now,
        instance: world.instance_sync.to_string(),
        world: Some(world.cloud_name.to_string()),
        name: world.name.to_string(),
        manifest: remote.put_bytes(&manifest).map_err(SyncError::folder)?,
        content,
        files: count,
        bytes,
        removed: false,
    }
    .named();
    Ok(Sending { commit, manifest })
}

/// How bringing a version here went.
pub enum Brought {
    /// The world is that version now; these are its files.
    Done(Vec<FileEntry>),
    /// Some of it isn't in the folder (yet): these contents. Nothing in the world was touched.
    Waiting(Vec<String>),
    /// The game started meanwhile. Nothing in the world was touched.
    Playing,
}

/// What happens to the world that's here when another version takes its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// It's in the cloud's history: an ordinary restore point, tidied away in time.
    Passing,
    /// Nobody else has it (any more): a restore point that stays until it's deleted by hand.
    ForGood,
}

/// A version's files, all in the restore point store.
pub struct Fetched {
    entries: Vec<FileEntry>,
    gathering: Gathering,
}

/// Gets everything a version holds into the restore point store, checked. The world isn't
/// touched. The error value of the inner result is what isn't in the folder (yet).
pub fn fetch(remote: &Remote, snapshots: &Snapshots, dir: &Path, commit: &Commit, free: Option<u64>, progress: &dyn Fn(u64, u64) -> Result<(), SyncError>) -> Result<Result<Fetched, Vec<String>>, SyncError> {
    let manifest: WorldManifest = match remote.get_json(&commit.manifest) {
        Ok(manifest) => manifest,
        Err(RemoteError::Missing) => {
            remote.ask_cloud_for(&commit.manifest);
            return Ok(Err(vec![commit.manifest.clone()]));
        }
        Err(error) => return Err(error.into()),
    };
    // (Older versions of Wisp listed the computer's own litter too.)
    let entries: Vec<FileEntry> = manifest.files.into_iter().filter(|file| worth_keeping(&file.path)).collect();
    check_names(dir, &entries)?;

    let mut seen = HashSet::new();
    let needed: Vec<&FileEntry> = entries.iter().filter(|file| seen.insert(file.hash.as_str()) && !snapshots.has_object(&file.hash)).collect();
    let total: u64 = needed.iter().map(|file| file.size).sum();
    if let Some(free) = free {
        // Once in the store and once in the world, and room to breathe. Files are counted as if
        // nothing were compressed: better to say so now than to stop halfway.
        let room = total * 2 + 64 * 1024 * 1024;
        if room > free {
            return Err(SyncError::NoRoom { needed: room, free });
        }
    }
    let mut gathering = Gathering::default();
    let mut done = 0;
    let mut waiting = Vec::new();
    progress(0, total)?;
    for file in needed {
        let source = remote.object_path(&file.hash);
        let arrived = match snapshots.import_object(&file.hash, &source, &mut gathering) {
            Err(error) if super::remote::not_yet(&error) => false,
            done => done?,
        };
        if arrived {
            done += file.size;
        } else {
            remote.ask_cloud_for(&file.hash);
            waiting.push(file.hash.clone());
        }
        progress(done, total)?;
    }
    Ok(if waiting.is_empty() { Ok(Fetched { entries, gathering }) } else { Err(waiting) })
}

/// Makes the world here a version that was fetched, in one go, with what was here kept first.
/// `hold` runs the last step while the instance can't be started, or says it's being played.
#[allow(clippy::too_many_arguments)]
pub fn place(snapshots: &Snapshots, world: &World, commit: &Commit, fetched: Fetched, keep: Keep, now: i64, hold: &dyn Fn(&mut dyn FnMut()) -> bool, going_on: &dyn Fn() -> Result<(), SyncError>, placing: &dyn Fn()) -> Result<Brought, SyncError> {
    let Fetched { entries, mut gathering } = fetched;
    if world.dir.join("level.dat").is_file() {
        let mine = |reason, label: Option<&str>| NewSnapshot { instance_id: world.instance_id, world: world.folder, name: world.name, reason, label: label.map(String::from), now };
        // (This also makes sure nothing is writing to it right now.)
        snapshots.current(world.dir, mine(SnapshotReason::Sync, None))?;
        if keep == Keep::ForGood {
            snapshots.create(world.dir, mine(SnapshotReason::BeforeRestore, Some("Before syncing")))?;
        }
    }
    let stopping = |_| going_on().map_err(|_| SnapshotError::Stopped);
    let mut prepared = Some(snapshots.prepare_files(world.dir, world.instance_id, world.folder, &commit.name, entries, &stopping)?);
    placing();
    let mut placed = None;
    let held = hold(&mut || {
        if !crate::worlds::is_open(world.dir)
            && let Some(prepared) = prepared.take()
        {
            placed = Some(prepared.place());
        }
    });
    let Some(placed) = placed.filter(|_| held) else { return Ok(Brought::Playing) };
    let files = placed?;
    snapshots.adopt(
        NewSnapshot { instance_id: world.instance_id, world: world.folder, name: &commit.name, reason: SnapshotReason::Sync, label: Some(format!("From {}", commit.device_name)), now: now + 1 },
        files.clone(),
        &mut gathering,
    )?;
    Ok(Brought::Done(files))
}

/// Refuses a version this computer's disk can't hold as it is, before anything's done with it.
fn check_names(world_dir: &Path, entries: &[FileEntry]) -> Result<(), SyncError> {
    if !entries.iter().any(|file| file.path == "level.dat") {
        return Err(SyncError::Odd("The cloud's copy has no level.dat, so it isn't a whole world.".into()));
    }
    for file in entries {
        plain_path(&file.path).map_err(|error| SyncError::Odd(format!("It has a file this computer can't have: {error}.")))?;
    }
    if world_dir.parent().is_some_and(ignores_case) {
        let mut names: HashMap<String, &str> = HashMap::new();
        for file in entries {
            if let Some(other) = names.insert(file.path.to_lowercase(), &file.path) {
                return Err(SyncError::Odd(format!("It has two files that are the same name to this computer: {other} and {}.", file.path)));
            }
        }
    }
    Ok(())
}

/// Whether a folder is on a drive where "World" and "world" are one name (most Macs and Windows).
pub(crate) fn ignores_case(dir: &Path) -> bool {
    let mut at = Some(dir);
    // The nearest folder on the way up that has a letter in its name and exists tells.
    while let Some(folder) = at {
        if let (Some(parent), Some(name)) = (folder.parent(), folder.file_name().and_then(|name| name.to_str()))
            && name.chars().any(|c| c.is_ascii_alphabetic())
            && folder.exists()
        {
            let swapped: String = name.chars().map(|c| if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect();
            return crate::disk::same_file(folder, &parent.join(swapped));
        }
        at = folder.parent();
    }
    false
}

/// A commit that ties several branches back together, with the contents of `like`. Every computer
/// that ties the same ones makes the very same commit, so they never answer each other.
pub fn join(remote: &Remote, heads: &[&Commit], like: &Commit, ancestors: Vec<String>) -> Result<Sending, SyncError> {
    let mut parents: Vec<String> = heads.iter().map(|commit| commit.id.clone()).collect();
    parents.sort();
    let mut aside: Vec<String> = heads.iter().filter(|commit| commit.content != like.content).map(|commit| commit.id.clone()).collect();
    aside.sort();
    let mut manifest: WorldManifest = remote.get_json(&like.manifest)?;
    manifest.notes = Notes { ancestors: Some(ancestors), aside, ..manifest.notes };
    let bytes = serde_json::to_vec(&manifest).map_err(std::io::Error::other)?;
    let at = heads.iter().map(|commit| commit.at).max().unwrap_or(like.at) + 1;
    let commit = Commit { parents, at, manifest: remote.put_bytes(&bytes).map_err(SyncError::folder)?, ..like.clone() }.named();
    Ok(Sending { commit, manifest: bytes })
}

/// A commit that marks a world (or instance) as taken out of the cloud.
pub fn removal(heads: &[&Commit], like: &Commit, who: &Who) -> Commit {
    Commit {
        parents: heads.iter().map(|commit| commit.id.clone()).collect(),
        device: who.device.to_string(),
        device_name: who.device_name.to_string(),
        at: who.now,
        manifest: String::new(),
        content: String::new(),
        files: 0,
        bytes: 0,
        removed: true,
        ..like.clone()
    }
    .named()
}

/// The start of a history of its own for a version that turned out to be another world than the
/// rest of its item (two computers each made a "New World"). The same on every computer.
pub fn own_start(of: &Commit) -> Commit {
    let name = own_name(of.world.as_deref().unwrap_or("World"), &of.device_name);
    Commit { item: world_key(&of.instance, &name), world: Some(name), parents: Vec::new(), ..of.clone() }.named()
}

/// "New World (Laptop)": the cloud name for a world whose own name is another's. Any computer can
/// have a folder of this name.
pub fn own_name(world: &str, device: &str) -> String {
    let device: String = device.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '\'') { c } else { '_' }).collect();
    format!("{} ({})", world.trim_end(), device.trim())
}

/// A version's seed: said by its manifest, or read from its files for one an older Wisp sent.
pub fn seed_of(remote: &Remote, snapshots: &Snapshots, commit: &Commit) -> Option<i64> {
    let manifest: WorldManifest = remote.get_json(&commit.manifest).ok()?;
    if manifest.notes.seed.is_some() || manifest.notes.ancestors.is_some() {
        return manifest.notes.seed;
    }
    let read = |path: &str| -> Option<crate::nbt::Tag> {
        let hash = &manifest.files.iter().find(|file| file.path == path)?.hash;
        let bytes = remote.get_bytes(hash).ok().or_else(|| {
            let mut bytes = Vec::new();
            crate::snapshots::unpack_checked(hash, std::fs::File::open(snapshots.object_file(hash)).ok()?, &mut bytes).ok()?.then_some(bytes)
        })?;
        crate::nbt::parse(&bytes).ok()
    };
    crate::worlds::seed_in(read("data/minecraft/world_gen_settings.dat").as_ref()).or_else(|| crate::worlds::seed_in(read("level.dat").as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_any_computer_can_have() {
        assert_eq!(own_name("New World", "Sam's MacBook"), "New World (Sam's MacBook)");
        assert_eq!(own_name("New World", "PC: living/room?"), "New World (PC_ living_room_)");
        assert!(crate::swap::windows_can_name(&own_name("Home", "a<b>|*\"")));
    }

    #[test]
    fn notes_travel_with_a_manifest_and_dont_have_to() {
        let old: WorldManifest = serde_json::from_str("{\"files\":[]}").unwrap();
        assert_eq!(old.notes, Notes::default());
        let new = WorldManifest { files: vec![], notes: Notes { ancestors: Some(vec!["a".into()]), seed: Some(-4), ..Notes::default() } };
        let text = serde_json::to_string(&new).unwrap();
        assert_eq!(text, "{\"files\":[],\"ancestors\":[\"a\"],\"seed\":-4}");
        assert_eq!(serde_json::from_str::<WorldManifest>(&text).unwrap().notes, new.notes);
    }

    #[test]
    fn knows_a_drive_that_ignores_case() {
        // Whatever this machine's temp folder is, the answer matches what the disk does.
        let dir = std::env::temp_dir().join(format!("wisp-case-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("probe"), b"").unwrap();
        assert_eq!(ignores_case(&dir), dir.join("PROBE").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
