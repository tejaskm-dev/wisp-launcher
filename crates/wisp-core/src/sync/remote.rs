//! The sync folder: what's in it and how it's written.
//!
//! ```text
//! Wisp/
//!   wisp-sync.json              what this folder is (written once)
//!   devices/<id>.json           one file per computer, only ever written by that computer
//!   objects/ab/cdef...          every file once, gzip-compressed, under the SHA-1 of its contents
//!   items/<key>/<commit>.json   each world's and instance's history: one small file per sync
//! ```
//!
//! Nothing in it is ever edited in place. A sync adds the objects it needs first and the commit
//! naming them last. Cloud apps (iCloud Drive, OneDrive, Dropbox, Syncthing...) deliver those
//! files in any order and whenever they like, so a computer that sees a commit before all its
//! objects have arrived waits for them; and two computers syncing the same thing at once leave
//! two commits (a fork Wisp can see), never a half-written file or a "conflicted copy".
//!
//! What a cloud app gets wrong is expected too: files that are there by name but still in the
//! cloud, cut short, damaged or lost. Everything is checked against its hash when it's read, a
//! commit says which ones came before it (so one that's missing is noticed), and computers ask
//! each other for what can't be found (`DeviceRecord::wants`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::disk::{self, NewFile};
use crate::snapshots::{copy_checked, unpack_checked};

/// The folder Wisp makes inside the storage you pick.
pub const FOLDER_NAME: &str = "Wisp";
const MARKER: &str = "wisp-sync.json";
/// Goes up when an older Wisp couldn't safely use the folder any more. Additions older ones can
/// ignore (new fields in manifests and device records) don't need it; a commit's own fields are
/// part of its name, so new ones must be plain text, numbers or lists of them.
const FORMAT: u32 = 1;
const OBJECTS: &str = "objects";
const ITEMS: &str = "items";
const DEVICES: &str = "devices";
/// How many earlier commits a manifest names: enough to recognise where a computer that was away
/// for months had got to.
pub const ANCESTORS: usize = 200;

#[derive(Debug, thiserror::Error)]
pub enum RemoteError {
    #[error("{0}")]
    Io(std::io::Error),
    /// Not in the folder (yet), or only in the cloud and not to be had right now.
    #[error("not there yet")]
    Missing,
    #[error("damaged: {0}")]
    Damaged(String),
}

impl From<std::io::Error> for RemoteError {
    fn from(error: std::io::Error) -> Self {
        if not_yet(&error) { Self::Missing } else { Self::Io(error) }
    }
}

/// Whether an error only means a cloud app hasn't brought a file (yet).
pub(crate) fn not_yet(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound || disk::is_cloud_away(error)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Marker {
    format: u32,
    #[serde(default)]
    created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemKind {
    World,
    Instance,
}

/// One sync of one world or instance: who made it, when, on top of which earlier ones, and the
/// object listing its files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    /// The SHA-1 of the rest of the commit (it names the file).
    #[serde(default)]
    pub id: String,
    pub item: String,
    pub kind: ItemKind,
    pub parents: Vec<String>,
    pub device: String,
    pub device_name: String,
    pub at: i64,
    /// The instance's sync id (for a world, the instance it belongs to).
    pub instance: String,
    /// A world's folder name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
    /// The world's or instance's name at the time.
    pub name: String,
    /// The object holding the full manifest (empty for a removal).
    pub manifest: String,
    /// What the manifest says, ignoring where and when it was made: commits with the same
    /// contents have the same one.
    pub content: String,
    pub files: u32,
    pub bytes: u64,
    /// Taken out of the cloud on purpose. Computers keep their own copies.
    #[serde(default)]
    pub removed: bool,
}

/// A computer that syncs to this folder, as it last described itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRecord {
    pub id: String,
    pub name: String,
    pub os: String,
    /// When it last checked in (Unix ms). While it plays, it checks in every minute.
    pub seen: i64,
    /// Instances it's playing right now.
    #[serde(default)]
    pub playing: Vec<Playing>,
    /// Files it needs and can't get (by SHA-1): mods Modrinth stopped serving, and anything that
    /// should have been in the folder and isn't. Whoever has one copies it in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wants: Vec<String>,
    /// How many worlds and instances it has seen in the folder. A computer that sees fewer knows
    /// its cloud app is still bringing the rest.
    #[serde(default)]
    pub items: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playing {
    /// The instance's item key.
    pub item: String,
    pub name: String,
    pub since: i64,
}

/// A quick look at a sync folder, for choosing one.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSummary {
    pub devices: Vec<String>,
    pub instances: u32,
    pub worlds: u32,
    /// The latest a computer checked in.
    pub last_seen: Option<i64>,
}

/// What a manifest says besides what's in the version: Wisps that don't know about these leave
/// them out, and never mind them being there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    /// Every commit before this one, nearest first (up to `ANCESTORS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ancestors: Option<Vec<String>>,
    /// The versions this one was chosen over: whoever has one keeps it when moving on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aside: Vec<String>,
    /// When the world was last played, by its own level.dat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
}

/// An item's commits as far as they can be read.
#[derive(Debug, Clone, Default)]
pub struct History {
    /// Oldest first.
    pub commits: Vec<Commit>,
    /// Commits that are there by name but can't be read: still in the cloud.
    pub away: u32,
    /// Commits that aren't whole, or not what their name says.
    pub garbled: u32,
    /// There's a commit only a newer Wisp understands.
    pub newer: bool,
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn sha1_hex(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// Item keys are made by Wisp from hex and dashes; anything else in the folder isn't one.
fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Whether a file is only a stand-in: its contents are in the cloud, and reading it fetches them.
fn is_stand_in(meta: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const SF_DATALESS: u32 = 0x4000_0000;
        meta.st_flags() & SF_DATALESS != 0
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // OFFLINE, RECALL_ON_OPEN and RECALL_ON_DATA_ACCESS.
        meta.file_attributes() & (0x1000 | 0x4_0000 | 0x40_0000) != 0
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = meta;
        false
    }
}

/// Commits already read, by file. They never change, so each is read once while Wisp runs.
static READ_COMMITS: Mutex<Option<HashMap<PathBuf, Commit>>> = Mutex::new(None);

enum ReadCommit {
    Good(Commit),
    Away,
    Garbled,
    Newer,
}

pub struct Remote {
    root: PathBuf,
    /// This computer's id, which keeps its half-written files apart from everyone else's.
    device: String,
    /// Folders that got new files since the last `settle`.
    touched: Mutex<BTreeSet<PathBuf>>,
    /// How many files the cloud app was asked for (each ask starts a program, so there's a limit).
    asked: AtomicU32,
}

impl Remote {
    /// `root` is the Wisp folder itself.
    pub fn new(root: impl Into<PathBuf>, device: &str) -> Self {
        Self { root: root.into(), device: device.to_string(), touched: Mutex::default(), asked: AtomicU32::new(0) }
    }

    /// Whether the folder is there to use (a drive can be unplugged, a cloud app signed out).
    pub fn reachable(&self) -> bool {
        self.root.is_dir()
    }

    pub fn is_set_up(&self) -> bool {
        self.root.join(MARKER).is_file()
    }

    /// Whether only a newer Wisp can use this folder.
    pub fn needs_newer_wisp(&self) -> std::io::Result<bool> {
        match std::fs::read(self.root.join(MARKER)) {
            Ok(bytes) => Ok(serde_json::from_slice::<Marker>(&bytes).is_ok_and(|marker| marker.format > FORMAT)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Makes the folder ready, leaving anything already in it alone.
    pub fn set_up(&self, now: i64) -> std::io::Result<()> {
        for dir in [OBJECTS, ITEMS, DEVICES] {
            disk::create_dir_all(&self.root.join(dir))?;
        }
        // An empty one is what a power cut left of it.
        if !std::fs::metadata(self.root.join(MARKER)).is_ok_and(|meta| meta.is_file() && (meta.len() > 0 || is_stand_in(&meta))) {
            let marker = serde_json::to_vec_pretty(&Marker { format: FORMAT, created_at: now }).map_err(std::io::Error::other)?;
            self.write_new(&self.root.join(MARKER), &marker)?;
        }
        Ok(())
    }

    /// Writes a file that must appear whole or not at all: written beside it under a name only
    /// this computer uses, flushed, then moved into place.
    fn write_new(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let parent = path.parent().expect("files in the sync folder have a folder");
        disk::create_dir_all(parent)?;
        let mut file = NewFile::create(&self.part(path))?;
        file.write_all(bytes)?;
        file.put(path)?;
        self.touch(parent);
        Ok(())
    }

    /// A name for a file while it's written, that no other computer and nothing else here uses.
    fn part(&self, path: &Path) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        path.with_file_name(format!(".{name}.{}-{}.{}.part", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed), self.device))
    }

    fn is_my_part(&self, name: &str) -> bool {
        name.starts_with('.') && name.ends_with(&format!(".{}.part", self.device))
    }

    fn touch(&self, dir: &Path) {
        self.touched.lock().unwrap_or_else(PoisonError::into_inner).insert(dir.to_path_buf());
    }

    /// Makes sure everything written so far is on the disk, before something that names it is.
    pub fn settle(&self) -> std::io::Result<()> {
        let touched = std::mem::take(&mut *self.touched.lock().unwrap_or_else(PoisonError::into_inner));
        for dir in &touched {
            disk::sync_dir(dir)?;
        }
        if touched.is_empty() { Ok(()) } else { disk::barrier(&self.root) }
    }

    // ── Objects ──

    pub fn object_path(&self, hash: &str) -> PathBuf {
        self.root.join(OBJECTS).join(&hash[..2]).join(&hash[2..])
    }

    /// Asks the cloud app to bring back a file it's holding in the cloud. iCloud Drive on older
    /// macOS leaves a `.name.icloud` stand-in until something asks for the file; other cloud apps
    /// (and newer macOS) bring files in as they're read, or simply haven't got them yet. Best
    /// effort.
    pub fn ask_cloud_for(&self, hash: &str) {
        if valid_hash(hash) {
            self.ask_for(&self.object_path(hash));
        }
    }

    fn ask_for(&self, path: &Path) {
        #[cfg(target_os = "macos")]
        if old_stand_in(path).is_some_and(|stand_in| stand_in.exists()) && self.asked.fetch_add(1, Ordering::Relaxed) < 64 {
            let asked = std::process::Command::new("/usr/bin/brctl")
                .arg("download")
                .arg(path)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
            if let Ok(mut asked) = asked {
                std::thread::spawn(move || asked.wait());
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (path, &self.asked);
    }

    /// Whether the folder has an object, going by its name (and that it isn't empty, which is all
    /// a power cut or a failed copy leaves). What's in it is checked when it's read.
    pub fn has(&self, hash: &str) -> bool {
        valid_hash(hash)
            && (std::fs::metadata(self.object_path(hash)).is_ok_and(|meta| meta.is_file() && (meta.len() > 0 || is_stand_in(&meta)))
                // iCloud's older kind of stand-in: it's there, only not on this disk.
                || (cfg!(target_os = "macos") && old_stand_in(&self.object_path(hash)).is_some_and(|stand_in| stand_in.exists())))
    }

    /// Like `has`, and also that it's all there, as far as a glance can tell: its last bytes say
    /// how long the contents are. For deciding whether to send a file again.
    pub fn has_whole(&self, hash: &str, size: u64) -> bool {
        if !self.has(hash) {
            return false;
        }
        let Ok(mut file) = std::fs::File::open(self.object_path(hash)) else { return true };
        // One that's only in the cloud isn't fetched just to be looked at.
        if file.metadata().is_ok_and(|meta| is_stand_in(&meta)) {
            return true;
        }
        let mut length = [0u8; 4];
        let read = file.seek(SeekFrom::End(-4)).and_then(|_| file.read_exact(&mut length));
        read.is_ok() && u32::from_le_bytes(length) == size as u32
    }

    fn open(&self, hash: &str) -> Result<std::fs::File, RemoteError> {
        if !valid_hash(hash) {
            return Err(RemoteError::Damaged(format!("{hash} isn't an object name")));
        }
        Ok(std::fs::File::open(self.object_path(hash))?)
    }

    fn put_with(&self, hash: &str, write: impl FnOnce(&mut NewFile) -> std::io::Result<bool>) -> std::io::Result<bool> {
        let target = self.object_path(hash);
        let bucket = target.parent().expect("objects have a folder");
        disk::create_dir_all(bucket)?;
        let mut file = NewFile::create(&self.part(&target))?;
        if !write(&mut file)? {
            return Ok(false);
        }
        file.put(&target)?;
        self.touch(bucket);
        Ok(true)
    }

    /// Copies contents that are already compressed (from the restore point store) in, checking
    /// them on the way. False when what's in the store isn't what its name says: nothing goes in
    /// then.
    pub fn put_compressed(&self, hash: &str, compressed: &Path) -> std::io::Result<bool> {
        let source = std::fs::File::open(compressed)?;
        self.put_with(hash, |file| copy_checked(hash, source, file))
    }

    /// Compresses a file in under its hash. False when that isn't its hash any more (it changed
    /// since it was worked out): nothing goes in then.
    pub fn put_file(&self, hash: &str, source: &Path) -> std::io::Result<bool> {
        let mut source = std::fs::File::open(source)?;
        self.put_with(hash, |file| {
            let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
            let mut hasher = Sha1::new();
            let mut buffer = vec![0u8; 1 << 17];
            loop {
                let read = source.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
                encoder.write_all(&buffer[..read])?;
            }
            encoder.finish()?;
            Ok(hex(&hasher.finalize()) == hash)
        })
    }

    /// Stores some bytes, compressed. Returns their hash.
    pub fn put_bytes(&self, bytes: &[u8]) -> std::io::Result<String> {
        let hash = sha1_hex(bytes);
        if !self.has_whole(&hash, bytes.len() as u64) {
            self.put_with(&hash, |file| {
                let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
                encoder.write_all(bytes)?;
                encoder.finish()?;
                Ok(true)
            })?;
        }
        Ok(hash)
    }

    /// Writes bytes under their hash even if something is there already (which another computer
    /// couldn't read). False when that isn't their hash.
    pub fn replace_bytes(&self, hash: &str, bytes: &[u8]) -> std::io::Result<bool> {
        if sha1_hex(bytes) != hash {
            return Ok(false);
        }
        self.put_with(hash, |file| {
            let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
            encoder.write_all(bytes)?;
            encoder.finish()?;
            Ok(true)
        })
    }

    /// Reads an object back into memory, checking it's the one its hash names.
    pub fn get_bytes(&self, hash: &str) -> Result<Vec<u8>, RemoteError> {
        let file = self.open(hash)?;
        let mut bytes = Vec::new();
        // A copy a cloud app is still writing reads short, or fails to unpack: not there yet.
        if unpack_checked(hash, file, &mut bytes)? { Ok(bytes) } else { Err(RemoteError::Missing) }
    }

    /// Reads a JSON object back.
    pub fn get_json<T: DeserializeOwned>(&self, hash: &str) -> Result<T, RemoteError> {
        serde_json::from_slice(&self.get_bytes(hash)?).map_err(|error| RemoteError::Damaged(error.to_string()))
    }

    /// Unpacks an object into a file being written, checking its contents. False when the object
    /// isn't (all) there yet.
    pub fn unpack(&self, hash: &str, file: &mut NewFile) -> std::io::Result<bool> {
        match self.open(hash) {
            Ok(object) => match unpack_checked(hash, object, file) {
                Err(error) if not_yet(&error) => Ok(false),
                done => done,
            },
            Err(RemoteError::Missing | RemoteError::Damaged(_)) => Ok(false),
            Err(RemoteError::Io(error)) => Err(error),
        }
    }

    // ── Items and their commits ──

    fn item_dir(&self, key: &str) -> PathBuf {
        self.root.join(ITEMS).join(key)
    }

    /// Every world and instance anyone has synced here. Not being able to look is an error: it
    /// isn't the same as there being none.
    pub fn items(&self) -> std::io::Result<Vec<String>> {
        let mut keys = Vec::new();
        for entry in std::fs::read_dir(self.root.join(ITEMS))? {
            let entry = entry?;
            let key = entry.file_name().to_string_lossy().into_owned();
            if valid_key(&key) && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                keys.push(key);
            }
        }
        keys.sort();
        Ok(keys)
    }

    /// An item's commits, and how much of its history can't be read. A cloud app's "conflicted
    /// copy" of a commit isn't one (its name says so).
    pub fn history(&self, key: &str) -> std::io::Result<History> {
        let mut history = History::default();
        let entries = match std::fs::read_dir(self.item_dir(key)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(history),
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(id) = name.strip_prefix('.').and_then(|name| name.strip_suffix(".json.icloud"))
                && valid_hash(id)
            {
                self.ask_for(&self.commit_path(key, id));
                history.away += 1;
                continue;
            }
            let Some(id) = name.strip_suffix(".json").filter(|id| valid_hash(id)) else { continue };
            match self.read_commit(key, id) {
                ReadCommit::Good(commit) => history.commits.push(commit),
                ReadCommit::Away => history.away += 1,
                ReadCommit::Garbled => history.garbled += 1,
                ReadCommit::Newer => history.newer = true,
            }
        }
        history.commits.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
        Ok(history)
    }

    fn commit_path(&self, key: &str, id: &str) -> PathBuf {
        self.item_dir(key).join(format!("{id}.json"))
    }

    fn read_commit(&self, key: &str, id: &str) -> ReadCommit {
        let path = self.commit_path(key, id);
        if let Some(known) = READ_COMMITS.lock().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|known| known.get(&path)) {
            return ReadCommit::Good(known.clone());
        }
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => return ReadCommit::Away,
        };
        let Ok(text) = std::str::from_utf8(&bytes) else { return ReadCommit::Garbled };
        // The name is checked against everything the commit says, including what this Wisp
        // doesn't know about.
        let Ok(Ordered(mut fields)) = serde_json::from_str::<Ordered>(text) else { return ReadCommit::Garbled };
        for (name, value) in &mut fields {
            if name == "id" {
                *value = serde_json::Value::String(String::new());
            }
        }
        if serde_json::to_vec(&Ordered(fields)).map(|bytes| sha1_hex(&bytes)).ok().as_deref() != Some(id) {
            return ReadCommit::Garbled;
        }
        match serde_json::from_str::<Commit>(text) {
            Ok(commit) if commit.id == id && commit.item == key => {
                READ_COMMITS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().insert(path, commit.clone());
                ReadCommit::Good(commit)
            }
            Ok(_) => ReadCommit::Garbled,
            Err(_) => ReadCommit::Newer,
        }
    }

    /// Adds a commit (with its id worked out: see `Commit::named`). Everything it needs is on the
    /// disk by then.
    pub fn write_commit(&self, commit: &Commit) -> std::io::Result<()> {
        self.settle()?;
        let path = self.commit_path(&commit.item, &commit.id);
        if !matches!(self.read_commit(&commit.item, &commit.id), ReadCommit::Good(_)) || !path.is_file() {
            self.write_new(&path, &serde_json::to_vec_pretty(commit).map_err(std::io::Error::other)?)?;
        }
        self.settle()
    }

    /// What a commit's manifest says about its place in the history. None when that can't be read
    /// (yet).
    pub fn notes(&self, commit: &Commit) -> Option<Notes> {
        static KNOWN: Mutex<Option<HashMap<String, Notes>>> = Mutex::new(None);
        if commit.manifest.is_empty() {
            return None;
        }
        if let Some(known) = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|known| known.get(&commit.id)) {
            return Some(known.clone());
        }
        let notes: Notes = self.get_json(&commit.manifest).ok()?;
        KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().insert(commit.id.clone(), notes.clone());
        Some(notes)
    }

    // ── Computers ──

    /// Every computer's record. A file whose name isn't its computer's id is a cloud app's
    /// "conflicted copy" of one.
    pub fn devices(&self) -> Vec<DeviceRecord> {
        std::fs::read_dir(self.root.join(DEVICES))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let id = name.strip_suffix(".json").filter(|id| valid_key(id))?;
                let record: DeviceRecord = serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok()?;
                (record.id == id).then_some(record)
            })
            .collect()
    }

    pub fn write_device(&self, record: &DeviceRecord) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(record).map_err(std::io::Error::other)?;
        self.write_new(&self.root.join(DEVICES).join(format!("{}.json", record.id)), &bytes)
    }

    // ── Looking after it ──

    /// What's in the folder, as another computer sees it: `this_device`'s own record (left by
    /// turning sync on here before) doesn't count as another computer.
    pub fn summary(&self, this_device: &str) -> RemoteSummary {
        let devices: Vec<DeviceRecord> = self.devices().into_iter().filter(|device| device.id != this_device).collect();
        let items = self.items().unwrap_or_default();
        RemoteSummary {
            devices: devices.iter().map(|device| device.name.clone()).collect(),
            instances: items.iter().filter(|key| key.starts_with("i-")).count() as u32,
            worlds: items.iter().filter(|key| key.starts_with("w-")).count() as u32,
            last_seen: devices.iter().map(|device| device.seen).max(),
        }
    }

    /// The space the folder takes.
    pub fn usage(&self) -> u64 {
        crate::storage::dir_size(&self.root)
    }

    /// Every object in the folder, with the size of its file.
    pub fn objects(&self) -> std::io::Result<Vec<(String, u64)>> {
        let mut found = Vec::new();
        for bucket in std::fs::read_dir(self.root.join(OBJECTS))? {
            let bucket = bucket?;
            let prefix = bucket.file_name().to_string_lossy().into_owned();
            if prefix.len() != 2 || !bucket.file_type()?.is_dir() {
                continue;
            }
            for object in std::fs::read_dir(bucket.path())? {
                let object = object?;
                let hash = format!("{prefix}{}", object.file_name().to_string_lossy());
                if valid_hash(&hash) {
                    found.push((hash, object.metadata().map_or(0, |meta| meta.len())));
                }
            }
        }
        Ok(found)
    }

    /// Reads an object through and says whether it's what its name says. Not being able to read
    /// it (it's in the cloud, and that's away) is an error.
    pub fn check_object(&self, hash: &str) -> Result<bool, RemoteError> {
        Ok(unpack_checked(hash, self.open(hash)?, &mut std::io::sink())?)
    }

    /// Forgets old history: per item, the oldest commits, down to the ten newest or two weeks
    /// (or sixty and three days, for a world synced many times a day), always from the oldest end
    /// and never the newest ones on any branch. Then contents nothing left refers to, once
    /// they've been unused for long enough (`unused_before` has since when they may go): a week if
    /// this computer let go of the last version with them itself, since another may be halfway
    /// through a sync that needs them; three months if it never knew what they were for, since
    /// that may still be on its way here. Nothing at all goes while any of the history can't be
    /// read, since that part may need what would be deleted.
    pub fn tidy(&self, now: i64, unused_before: &BTreeMap<String, i64>, manifest_files: impl Fn(&Commit) -> Option<Vec<String>>) -> std::io::Result<Tidied> {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        let mut tidied = Tidied::default();
        let mut referenced: HashSet<String> = HashSet::new();
        let mut old: Vec<PathBuf> = Vec::new();
        let mut let_go: HashSet<String> = HashSet::new();
        for key in self.items()? {
            let history = self.history(&key)?;
            if history.away > 0 || history.garbled > 0 || history.newer {
                return Ok(tidied);
            }
            let commits = history.commits;
            let here: HashSet<&str> = commits.iter().map(|commit| commit.id.as_str()).collect();
            let parents: HashSet<&str> = commits.iter().flat_map(|commit| commit.parents.iter().map(String::as_str)).collect();
            let mut going: HashSet<&str> = HashSet::new();
            for (index, commit) in commits.iter().enumerate() {
                let newer = commits.len() - 1 - index;
                let age = now - commit.at;
                let spare = (newer >= 10 && age > 14 * DAY) || (newer >= 60 && age > 3 * DAY);
                // Only from the oldest end: a hole in the middle looks like a fork to older Wisps.
                let oldest = commit.parents.iter().all(|parent| !here.contains(parent.as_str()) || going.contains(parent.as_str()));
                if spare && oldest && parents.contains(commit.id.as_str()) {
                    going.insert(&commit.id);
                    old.push(self.commit_path(&key, &commit.id));
                    let_go.insert(commit.manifest.clone());
                    let_go.extend(manifest_files(commit).unwrap_or_default());
                    continue;
                }
                if commit.manifest.is_empty() {
                    continue;
                }
                // A parent that isn't here, and that nothing accounts for, may be on its way.
                let torn = commit.parents.iter().any(|parent| !here.contains(parent.as_str()));
                if torn && commits.len() < 10 {
                    return Ok(Tidied::default());
                }
                referenced.insert(commit.manifest.clone());
                match manifest_files(commit) {
                    Some(hashes) => referenced.extend(hashes),
                    // A manifest that can't be read yet (still arriving): keep everything.
                    None => return Ok(Tidied::default()),
                }
            }
        }
        tidied.done = true;
        for path in old {
            tidied.freed += std::fs::metadata(&path).map_or(0, |meta| meta.len());
            disk::remove_file(&path)?;
            if let Some(known) = READ_COMMITS.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
                known.remove(&path);
            }
        }
        for (hash, size) in self.objects()? {
            if referenced.contains(&hash) {
                continue;
            }
            let since = unused_before.get(&hash).copied();
            // (A clock that was set back starts the wait again.)
            let may_go = since.filter(|at| *at <= now + 90 * DAY).unwrap_or(now + if let_go.contains(&hash) { 6 * DAY } else { 90 * DAY });
            if may_go <= now {
                disk::remove_file(&self.object_path(&hash))?;
                tidied.freed += size;
            } else {
                tidied.unused.insert(hash, may_go);
            }
        }
        self.clear_leftovers();
        Ok(tidied)
    }

    /// Removes this computer's own half-written files that a crash left behind.
    fn clear_leftovers(&self) {
        let mut pending = vec![self.root.clone()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    pending.push(entry.path());
                } else if self.is_my_part(&entry.file_name().to_string_lossy()) {
                    let old = entry.metadata().and_then(|meta| meta.modified()).ok().and_then(|time| time.elapsed().ok());
                    if old.is_some_and(|age| age > std::time::Duration::from_secs(24 * 60 * 60)) {
                        let _ = disk::remove_file(&entry.path());
                    }
                }
            }
        }
    }
}

/// What tidying did.
#[derive(Debug, Default)]
pub struct Tidied {
    /// Whether it went through (rather than leaving everything because something can't be read).
    pub done: bool,
    pub freed: u64,
    /// Contents nothing refers to, kept for now, and from when a tidy may delete them.
    pub unused: BTreeMap<String, i64>,
}

/// Where iCloud Drive on older macOS keeps the stand-in for a file it holds in the cloud.
fn old_stand_in(path: &Path) -> Option<PathBuf> {
    Some(path.with_file_name(format!(".{}.icloud", path.file_name()?.to_string_lossy())))
}

/// A JSON object with its fields in the order they were written, known or not: what a commit's
/// name is worked out from.
struct Ordered(Vec<(String, serde_json::Value)>);

impl Serialize for Ordered {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(name, value)| (name, value)))
    }
}

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;
        impl<'de> serde::de::Visitor<'de> for Fields {
            type Value = Ordered;
            fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
                out.write_str("an object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
                let mut fields = Vec::new();
                while let Some(field) = map.next_entry()? {
                    fields.push(field);
                }
                Ok(Ordered(fields))
            }
        }
        deserializer.deserialize_map(Fields)
    }
}

impl Commit {
    /// The commit with its id worked out, ready to be written.
    pub fn named(mut self) -> Self {
        self.id = commit_id(&self);
        self
    }
}

/// A commit's id: the SHA-1 of everything else in it.
pub fn commit_id(commit: &Commit) -> String {
    let mut bare = commit.clone();
    bare.id = String::new();
    sha1_hex(&serde_json::to_vec(&bare).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-remote-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn commit(item: &str, parents: &[&str], at: i64, content: &str) -> Commit {
        Commit {
            id: String::new(),
            item: item.into(),
            kind: ItemKind::World,
            parents: parents.iter().map(|parent| parent.to_string()).collect(),
            device: "a1".into(),
            device_name: "Laptop".into(),
            at,
            instance: "abc".into(),
            world: Some("New World".into()),
            name: "New World".into(),
            manifest: String::new(),
            content: content.into(),
            files: 0,
            bytes: 0,
            removed: false,
        }
    }

    #[test]
    fn objects_go_in_once_and_come_out_checked() {
        let root = temp("objects");
        let remote = Remote::new(&root, "a1");
        remote.set_up(1).unwrap();
        assert!(remote.is_set_up());

        let source = root.join("source.txt");
        std::fs::write(&source, b"hello region").unwrap();
        let hash = sha1_hex(b"hello region");
        assert!(!remote.has(&hash));
        assert!(remote.put_file(&hash, &source).unwrap());
        assert!(remote.has(&hash) && remote.has_whole(&hash, 12) && !remote.has_whole(&hash, 13));
        assert_eq!(remote.get_bytes(&hash).unwrap(), b"hello region");
        // A file that isn't what it was said to be doesn't go in under that name.
        let other = sha1_hex(b"something else");
        assert!(!remote.put_file(&other, &source).unwrap());
        assert!(!remote.put_compressed(&other, &remote.object_path(&hash)).unwrap());
        assert!(!remote.has(&other));

        // A copy that's still arriving (cut short) doesn't count as there.
        let object = remote.object_path(&hash);
        let bytes = std::fs::read(&object).unwrap();
        std::fs::write(&object, &bytes[..bytes.len() / 2]).unwrap();
        assert!(matches!(remote.get_bytes(&hash), Err(RemoteError::Missing)));
        assert!(!remote.has_whole(&hash, 12));
        assert!(!remote.check_object(&hash).unwrap());
        // An empty one is what a power cut leaves: that isn't having it, and it's put back.
        std::fs::write(&object, b"").unwrap();
        assert!(!remote.has(&hash));
        assert!(remote.put_file(&hash, &source).unwrap());
        assert!(remote.check_object(&hash).unwrap());

        let manifest = remote.put_bytes(b"[\"a\",\"b\"]").unwrap();
        assert_eq!(remote.get_json::<Vec<String>>(&manifest).unwrap(), vec!["a", "b"]);
        assert!(matches!(remote.get_json::<Vec<String>>(&"0".repeat(40)), Err(RemoteError::Missing)));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn commits_are_named_by_their_contents_and_impostors_are_ignored() {
        let root = temp("commits");
        let remote = Remote::new(&root, "a1");
        remote.set_up(1).unwrap();
        let first = commit("w-abc-1", &[], 10, "x").named();
        let second = commit("w-abc-1", &[&first.id], 20, "y").named();
        remote.write_commit(&first).unwrap();
        remote.write_commit(&second).unwrap();
        assert_eq!(remote.history("w-abc-1").unwrap().commits.iter().map(|c| c.id.clone()).collect::<Vec<_>>(), vec![first.id.clone(), second.id.clone()]);

        // A cloud app's "conflicted copy", a half-written file and a tampered one are all skipped.
        let dir = root.join("items/w-abc-1");
        std::fs::copy(dir.join(format!("{}.json", first.id)), dir.join(format!("{} (1).json", first.id))).unwrap();
        std::fs::write(dir.join(format!("{}.json", "1".repeat(40))), b"{\"id\":").unwrap();
        let mut forged = second.clone();
        forged.content = "z".into();
        std::fs::write(dir.join(format!("{}.json", "2".repeat(40))), serde_json::to_vec(&Commit { id: "2".repeat(40), ..forged }).unwrap()).unwrap();
        let history = remote.history("w-abc-1").unwrap();
        assert_eq!((history.commits.len(), history.garbled, history.away, history.newer), (2, 2, 0, false));
        assert_eq!(remote.items().unwrap(), vec!["w-abc-1".to_string()]);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Fields this Wisp doesn't know still count towards a commit's name; one it can't make sense
    /// of at all is a newer Wisp's, not a damaged one.
    #[test]
    fn commits_from_a_newer_wisp_are_recognised() {
        let root = temp("newer");
        let remote = Remote::new(&root, "a1");
        remote.set_up(1).unwrap();
        assert!(!remote.needs_newer_wisp().unwrap());
        let put = |json: String| {
            let id = sha1_hex(json.as_bytes());
            let whole = json.replacen("\"id\":\"\"", &format!("\"id\":\"{id}\""), 1);
            std::fs::create_dir_all(root.join("items/w-abc-1")).unwrap();
            std::fs::write(root.join(format!("items/w-abc-1/{id}.json")), whole).unwrap();
        };
        let plain = serde_json::to_string(&commit("w-abc-1", &[], 10, "x")).unwrap();
        put(plain.replacen("\"removed\":false", "\"removed\":false,\"mood\":\"sunny\"", 1));
        let history = remote.history("w-abc-1").unwrap();
        assert_eq!((history.commits.len(), history.newer), (1, false));
        put(plain.replacen("\"kind\":\"world\"", "\"kind\":\"dimension\"", 1));
        let history = remote.history("w-abc-1").unwrap();
        assert_eq!((history.commits.len(), history.garbled, history.newer), (1, 0, true));
        std::fs::write(root.join(MARKER), b"{\"format\":2,\"createdAt\":1}").unwrap();
        assert!(remote.needs_newer_wisp().unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_conflicted_copy_of_a_computer_isnt_another_computer() {
        let root = temp("devices");
        let remote = Remote::new(&root, "a1");
        remote.set_up(1).unwrap();
        let record = DeviceRecord { id: "a1".into(), name: "Laptop".into(), os: "macOS".into(), seen: 1, playing: vec![], wants: vec![], items: 0 };
        remote.write_device(&record).unwrap();
        std::fs::copy(root.join("devices/a1.json"), root.join("devices/a1-Laptop.json")).unwrap();
        assert_eq!(remote.devices(), vec![record]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
