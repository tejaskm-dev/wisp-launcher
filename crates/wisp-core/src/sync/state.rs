//! What this computer remembers about syncing, in `<data>/sync/`: its own id, the folder in use,
//! and for every world and instance, the commit it last synced with.
//!
//! Forgetting it would mean asking about worlds that were settled long ago, so it's kept twice
//! (`state.json` and the version before it), and never replaced with a blank one because it
//! couldn't be read just now.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rand_core::RngCore;
use serde::{Deserialize, Serialize};

use super::folders::FolderKind;
use super::remote::Commit;
use crate::disk;

const STATE: &str = "state.json";
const STATE_BEFORE: &str = "state.before.json";
const HASHES: &str = "hashes.json";
const BASES: &str = "bases";
const LOG: &str = "log.json";
const LOCK: &str = "lock";
const UNUSED: &str = "unused.json";
/// How much of what sync did is kept to look back on.
const LOG_LINES: usize = 40;

/// Where this computer syncs to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderChoice {
    /// The Wisp folder itself.
    pub path: PathBuf,
    pub kind: FolderKind,
    /// "iCloud Drive", "OneDrive"... as the sync page shows it.
    pub label: String,
    /// When sync was turned on here.
    pub since: i64,
}

/// Where an item stood after its last sync on this computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Synced {
    /// The commit both sides agreed on.
    pub base: String,
    /// What this computer's copy held then (its content hash).
    pub content: String,
    /// When that commit was made, and by which computer.
    pub at: i64,
    pub device: String,
    /// A world's seed: another seed under the same folder name is another world.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// The commit itself, to put back if the cloud app loses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<Commit>,
}

/// Where a world is on this computer when that isn't where its name in the cloud says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// Its folder here.
    pub folder: String,
    /// Its folder name in the cloud (what its key is worked out from).
    pub name: String,
}

/// When this computer last saw another one check in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Sighting {
    /// What the other one's clock said when it did.
    pub seen: i64,
    /// What this one's clock said when that was first noticed.
    pub noticed: i64,
    /// How far its clock is ahead of this one's (behind, when negative), as near as can be told:
    /// the most it ever was when a check-in was noticed. None until one was seen arriving.
    #[serde(default)]
    pub ahead: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub device_id: String,
    /// The computer that made this id up. Another one means everything was copied over from
    /// there, and that computer may well still be syncing under the same id.
    pub machine: Option<String>,
    pub folder: Option<FolderChoice>,
    pub items: BTreeMap<String, Synced>,
    /// Items this computer said no to (taken out of the cloud here, or a big download it was asked
    /// about): not fetched again unless asked.
    pub declined: BTreeSet<String>,
    /// Files Modrinth has, by SHA-1, with where to download them (None: Modrinth doesn't have it).
    pub known_files: BTreeMap<String, Option<String>>,
    /// When the folder's old history was last tidied (by this computer).
    pub last_tidy: i64,
    /// When this computer last finished a sync.
    pub last_synced: Option<i64>,
    /// Files this computer couldn't get, asked of the other computers.
    pub wanted: BTreeSet<String>,
    /// Worlds whose folder here isn't called what it's called in the cloud (by item key), because
    /// that name was taken here, or this system can't have it.
    pub places: BTreeMap<String, Place>,
    /// Worlds synced here once whose folder isn't here any more. If one of that name turns up
    /// again, it's another world until it proves to be the same.
    pub gone: BTreeSet<String>,
    /// The folder used before sync was turned off: turning it on with the same one goes on where
    /// it left off.
    pub last_folder: Option<PathBuf>,
    /// Commits about to be added to the folder. One that's there when Wisp starts again was
    /// finished, even if Wisp stopped before it could remember that.
    pub sending: BTreeMap<String, Commit>,
    /// Since when each item has been waiting for something to arrive.
    pub waits: BTreeMap<String, i64>,
    /// Other computers' check-ins, by this computer's clock (theirs may be wrong).
    pub sightings: BTreeMap<String, Sighting>,
    /// Files put in the folder again because another computer asked, and when.
    pub resent: BTreeMap<String, i64>,
    /// When the folder was last measured.
    pub last_usage: i64,
    /// When this computer last made sure its worlds' files are all still in the folder.
    pub last_check: i64,
}

/// Something sync did, in words.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub at: i64,
    pub kind: EventKind,
    pub text: String,
    pub key: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EventKind {
    Sent,
    Brought,
    Settled,
    KeptBoth,
    /// Something missing or damaged in the folder was put right.
    Repaired,
    /// An update that was cut off (a crash, a power cut) was finished.
    Finished,
    Restored,
    Removed,
    Problem,
}

pub struct Store {
    dir: PathBuf,
}

/// Only one Wisp on this computer syncs at a time; dropped, the next one may.
pub struct Turn(Option<std::fs::File>);

impl Drop for Turn {
    /// Closing the file isn't enough: a program started at that moment holds on to it for a bit,
    /// and the lock with it.
    fn drop(&mut self) {
        if let Some(file) = &self.0 {
            let _ = file.unlock();
        }
    }
}

/// A fresh random id for a computer or an instance.
pub fn random_id() -> String {
    let mut bytes = [0u8; 8];
    rand_core::OsRng.fill_bytes(&mut bytes);
    super::remote::hex(&bytes)
}

impl Store {
    /// `data` is Wisp's data folder.
    pub fn new(data: &Path) -> Self {
        Self { dir: data.join("sync") }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The saved state, with this computer's id made up the first time. A damaged file falls back
    /// on the one before it. Not being able to read it is an error, never a fresh start.
    pub fn load(&self) -> std::io::Result<State> {
        let mut state = match self.read(STATE)? {
            Read::Good(state) => state,
            Read::None => State::default(),
            Read::Damaged => match self.read(STATE_BEFORE)? {
                Read::Good(state) => state,
                _ => {
                    // Kept, in case someone can make something of it.
                    let _ = std::fs::copy(self.dir.join(STATE), self.dir.join("state.damaged.json"));
                    State::default()
                }
            },
        };
        let machine = crate::device::machine_id();
        let copied = state.machine.is_some() && machine.is_some() && state.machine != machine;
        if state.device_id.is_empty() || copied {
            state.device_id = random_id();
            state.machine = machine;
            state.sending.clear();
            self.save(&state)?;
        } else if state.machine.is_none() {
            state.machine = machine;
        }
        Ok(state)
    }

    fn read(&self, name: &str) -> std::io::Result<Read> {
        match std::fs::read(self.dir.join(name)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).map_or(Read::Damaged, Read::Good)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Read::None),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, state: &State) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(state).map_err(std::io::Error::other)?;
        let path = self.dir.join(STATE);
        if let Ok(before) = std::fs::read(&path) {
            if before == bytes {
                return Ok(());
            }
            // The one before stays, unless it's the damaged one.
            if serde_json::from_slice::<serde::de::IgnoredAny>(&before).is_ok() {
                disk::write(&self.dir.join(STATE_BEFORE), &before)?;
            }
        }
        disk::write(&path, &bytes)
    }

    /// Waits its turn if another Wisp is syncing. None when it doesn't get one in time.
    pub fn turn(&self, wait: std::time::Duration) -> std::io::Result<Option<Turn>> {
        std::fs::create_dir_all(&self.dir)?;
        let file = std::fs::File::options().create(true).append(true).open(self.dir.join(LOCK))?;
        let until = std::time::Instant::now() + wait;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Some(Turn(Some(file)))),
                Err(std::fs::TryLockError::WouldBlock) if std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(100)),
                Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
                // A drive that can't lock files: there's nothing to go by.
                Err(std::fs::TryLockError::Error(_)) => return Ok(Some(Turn(None))),
            }
        }
    }

    // ── What an item was at its last sync ──

    fn base_file(&self, key: &str) -> PathBuf {
        self.dir.join(BASES).join(format!("{key}.json"))
    }

    fn sent_file(&self, key: &str) -> PathBuf {
        self.dir.join(BASES).join(format!("{key}.sent"))
    }

    /// An instance's "before" for three-way merges: what both sides had at its last sync.
    pub fn base<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_slice(&std::fs::read(self.base_file(key)).ok()?).ok()
    }

    pub fn set_base<T: Serialize>(&self, key: &str, manifest: &T) -> std::io::Result<()> {
        write_json(&self.base_file(key), manifest)
    }

    /// The manifest of the commit an item last synced with, byte for byte: what to put back if
    /// the cloud app loses it.
    pub fn sent(&self, key: &str) -> Option<Vec<u8>> {
        std::fs::read(self.sent_file(key)).ok()
    }

    pub fn set_sent(&self, key: &str, manifest: &[u8]) -> std::io::Result<()> {
        if self.sent(key).as_deref() == Some(manifest) { Ok(()) } else { disk::write(&self.sent_file(key), manifest) }
    }

    pub fn forget_item(&self, key: &str) {
        let _ = disk::remove_file(&self.base_file(key));
        let _ = disk::remove_file(&self.sent_file(key));
    }

    /// Contents the last tidy found unused, and from when they may be deleted.
    pub fn unused(&self) -> BTreeMap<String, i64> {
        std::fs::read(self.dir.join(UNUSED)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn set_unused(&self, hashes: &BTreeMap<String, i64>) -> std::io::Result<()> {
        write_json(&self.dir.join(UNUSED), &hashes)
    }

    /// Where downloads wait until everything an update needs is there.
    pub fn downloads(&self) -> PathBuf {
        self.dir.join("downloads")
    }

    // ── What sync did ──

    /// The last things sync did, newest first.
    pub fn log(&self) -> Vec<Event> {
        std::fs::read(self.dir.join(LOG)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Adds to it (oldest of `events` first). The same problem again only moves up.
    pub fn note(&self, events: Vec<Event>) {
        if events.is_empty() {
            return;
        }
        let mut log = self.log();
        for event in events {
            if event.kind == EventKind::Problem {
                log.retain(|known| !(known.kind == EventKind::Problem && known.key == event.key && known.text == event.text));
            }
            log.insert(0, event);
        }
        log.truncate(LOG_LINES);
        let _ = write_json(&self.dir.join(LOG), &log);
    }

    pub fn hash_cache(&self) -> HashCache {
        HashCache {
            path: self.dir.join(HASHES),
            entries: std::fs::read(self.dir.join(HASHES)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default(),
            dirty: false,
        }
    }
}

enum Read {
    Good(State),
    Damaged,
    None,
}

pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    disk::write(path, &serde_json::to_vec(value).map_err(std::io::Error::other)?)
}

/// SHA-1s of instance files (mods, configs, packs), kept with each file's size and time so an
/// unchanged file isn't read again on every sync.
pub struct HashCache {
    path: PathBuf,
    entries: BTreeMap<String, (u64, i64, String)>,
    dirty: bool,
}

impl HashCache {
    pub fn hash(&mut self, file: &Path) -> std::io::Result<(String, u64)> {
        let meta = std::fs::metadata(file)?;
        let modified = meta.modified().ok();
        let time = modified.and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |elapsed| elapsed.as_millis() as i64);
        let key = file.to_string_lossy().into_owned();
        if let Some((size, known, hash)) = self.entries.get(&key)
            && *size == meta.len()
            && *known == time
        {
            return Ok((hash.clone(), *size));
        }
        let (hash, size) = crate::snapshots::hash_all(std::fs::File::open(file)?)?;
        // A file written in the last moments could be written again without its time changing, so
        // it isn't remembered yet.
        if modified.and_then(|time| time.elapsed().ok()).is_some_and(|age| age > std::time::Duration::from_millis(2500)) {
            self.entries.insert(key, (size, time, hash.clone()));
            self.dirty = true;
        } else if self.entries.remove(&key).is_some() {
            self.dirty = true;
        }
        Ok((hash, size))
    }

    pub fn save(&mut self) {
        if self.dirty {
            // Forget files that are gone, so the cache doesn't grow forever.
            self.entries.retain(|path, _| Path::new(path).exists());
            let _ = write_json(&self.path, &self.entries);
            self.dirty = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::faults::{Trouble, with};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-sync-state-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn at(synced: i64) -> State {
        State { device_id: "abc".into(), machine: crate::device::machine_id(), last_synced: Some(synced), ..State::default() }
    }

    #[test]
    fn whatever_happens_the_state_is_the_last_one_or_the_one_before() {
        let data = temp("cut");
        let store = Store::new(&data);
        store.save(&at(1)).unwrap();
        let steps = with(Trouble::None, 0, None, || store.save(&at(2)).unwrap()).steps;
        for trouble in [Trouble::Crash, Trouble::PowerCut { names: false }, Trouble::PowerCut { names: true }, Trouble::Full] {
            for step in 1..=steps {
                let _ = std::fs::remove_dir_all(&data);
                store.save(&at(1)).unwrap();
                let _ = with(trouble, step, None, || store.save(&at(2)));
                let now = store.load().unwrap();
                assert!(now.device_id == "abc" && matches!(now.last_synced, Some(1 | 2)), "{trouble:?} at {step}: {now:?}");
            }
        }
        // Damaged all the same (a failing disk): the one before it is used.
        store.save(&at(3)).unwrap();
        store.save(&at(4)).unwrap();
        std::fs::write(store.dir().join(STATE), b"\0\0\0\0").unwrap();
        assert_eq!(store.load().unwrap().last_synced, Some(3));
        // And saving then doesn't push the damaged one into its place.
        store.save(&at(5)).unwrap();
        std::fs::write(store.dir().join(STATE), b"").unwrap();
        assert_eq!(store.load().unwrap().last_synced, Some(3));
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn a_state_that_cant_be_read_isnt_a_fresh_start() {
        use std::os::unix::fs::PermissionsExt;
        let data = temp("locked");
        let store = Store::new(&data);
        store.save(&at(1)).unwrap();
        let path = store.dir().join(STATE);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&path).is_err() {
            assert!(store.load().is_err());
        }
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(store.load().unwrap().last_synced, Some(1));
        std::fs::remove_dir_all(data).unwrap();
    }

    /// Everything on this computer copied to a new one (Migration Assistant, a cloned drive): the
    /// new one is a computer of its own, and still knows its worlds.
    #[test]
    fn a_copied_computer_gets_its_own_id() {
        if crate::device::machine_id().is_none() {
            return;
        }
        let data = temp("copied");
        let store = Store::new(&data);
        store.save(&State { machine: Some("the old computer".into()), ..at(7) }).unwrap();
        let state = store.load().unwrap();
        assert_ne!(state.device_id, "abc");
        assert_eq!(state.last_synced, Some(7));
        assert_eq!(store.load().unwrap().device_id, state.device_id);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn one_wisp_syncs_at_a_time() {
        let data = temp("turn");
        let store = Store::new(&data);
        let first = store.turn(std::time::Duration::ZERO).unwrap();
        assert!(first.is_some());
        assert!(store.turn(std::time::Duration::from_millis(150)).unwrap().is_none());
        drop(first);
        assert!(store.turn(std::time::Duration::ZERO).unwrap().is_some());
        std::fs::remove_dir_all(data).unwrap();
    }
}
