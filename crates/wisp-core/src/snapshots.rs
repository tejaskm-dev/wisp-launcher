//! Restore points: copies of a world you can go back to, stored the way git stores commits.
//!
//! Every file is kept once, compressed, under the SHA-1 of its contents ("objects"), and a
//! restore point is a manifest listing which object each file in the world had. A file that
//! didn't change between two restore points costs nothing the second time, so the restore
//! point Wisp takes after each play session only stores the region files that session touched.
//! Like git's index, a file whose size and time match the last restore point isn't read again.
//!
//! They have to hold when everything else goes wrong, so: a file is read once, and stored under
//! the hash of exactly the bytes that were stored; it's on the disk before the manifest that
//! needs it; it's checked against its hash again on the way out; and a world being put back
//! changes in one go (see `swap`), never file by file.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::disk::{self, NewFile};
use crate::swap::{Swap, plain_path};
use crate::worlds::SESSION_LOCK;

const OBJECTS: &str = "objects";
const SNAPSHOTS: &str = "snapshots";
const INDEX: &str = "index.json";
/// A file changed this close to when a restore point was taken may have changed again without its
/// time showing it (some drives only count whole seconds, or two), so it's read again.
const SETTLED_MS: i64 = 2500;
/// Half-written objects older than this were left by a crash.
const LEFTOVER: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SnapshotReason {
    /// Taken after a play session.
    Auto,
    /// Made from the journal or the world's page.
    Manual,
    /// The world as it was just before a restore, so the restore can be undone.
    BeforeRestore,
    /// Kept when the world synced: sent from this computer, or brought from another one.
    Sync,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    /// Relative to the world folder, with forward slashes.
    pub path: String,
    pub hash: String,
    pub size: u64,
    /// Unix milliseconds.
    pub modified: i64,
}

/// A restore point without its file list: what lists and the journal show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// The SHA-1 of the restore point, like a commit hash.
    pub id: String,
    pub instance_id: String,
    /// The world's folder.
    pub world: String,
    /// The world's name when it was taken.
    pub name: String,
    pub created_at: i64,
    pub reason: SnapshotReason,
    #[serde(default)]
    pub label: Option<String>,
    pub files: u32,
    pub total_bytes: u64,
    /// What this restore point added to the store (files no earlier one had).
    pub added_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    #[serde(flatten)]
    summary: Summary,
    entries: Vec<FileEntry>,
}

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("that restore point is gone")]
    Missing,
    #[error("the restore point is damaged: {0}")]
    Damaged(String),
    /// Something else (usually the game) is changing the world right now.
    #[error("the world is changing right now")]
    Changing,
    /// It was asked to stop, before anything was changed.
    #[error("stopped")]
    Stopped,
}

/// What a new restore point is for.
pub struct NewSnapshot<'a> {
    pub instance_id: &'a str,
    /// The world's folder name.
    pub world: &'a str,
    pub name: &'a str,
    pub reason: SnapshotReason,
    pub label: Option<String>,
    pub now: i64,
}

pub struct Snapshots {
    root: PathBuf,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn modified_ms(metadata: &std::fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// A file's SHA-1, as lowercase hex.
pub(crate) fn hash_file(path: &Path) -> std::io::Result<String> {
    hash_all(std::fs::File::open(path)?).map(|(hash, _)| hash)
}

/// The SHA-1 of everything a reader gives, and how much that was.
pub(crate) fn hash_all(mut reader: impl Read) -> std::io::Result<(String, u64)> {
    let mut hasher = Sha1::new();
    let mut buffer = vec![0u8; 1 << 17];
    let mut size = 0;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            return Ok((hex(&hasher.finalize()), size));
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
}

/// Files computers scatter about by themselves: not part of a world, and a new one is no change.
fn junk(name: &str) -> bool {
    matches!(name, ".DS_Store" | "Thumbs.db" | "ehthumbs.db" | "desktop.ini" | "Icon\r") || name.starts_with("._") || name.ends_with(".wisp-restore") || name.ends_with(".wisp-sync")
}

/// Whether a manifest's path is a file worth keeping (older versions of Wisp listed junk too).
pub(crate) fn worth_keeping(relative: &str) -> bool {
    !relative.rsplit('/').next().is_some_and(|name| junk(name) || name == SESSION_LOCK)
}

struct WorldFile {
    /// Relative to the world, with forward slashes.
    relative: String,
    path: PathBuf,
    size: u64,
    modified: i64,
}

/// A world's files, and what couldn't be listed as one.
#[derive(Default)]
struct Listing {
    files: Vec<WorldFile>,
    /// Links to files elsewhere, and names that aren't text. Restore points leave them alone:
    /// neither kept nor removed.
    odd: Vec<String>,
}

impl Listing {
    /// Whether nothing was added, removed or written since `earlier`.
    fn same_as(&self, earlier: &Listing) -> bool {
        self.files.len() == earlier.files.len() && self.files.iter().zip(&earlier.files).all(|(a, b)| a.relative == b.relative && a.size == b.size && a.modified == b.modified)
    }
}

/// Everything in a world. A folder that can't be read is an error, not an empty one: taking it
/// for empty would mean "these files are gone".
fn world_files(world_dir: &Path) -> std::io::Result<Listing> {
    let mut found = Listing::default();
    let mut pending = vec![(world_dir.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                found.odd.push(format!("{prefix}{}", name.to_string_lossy()));
                continue;
            };
            let relative = format!("{prefix}{name}");
            if kind.is_dir() {
                pending.push((entry.path(), format!("{relative}/")));
            } else if kind.is_file() {
                if name == SESSION_LOCK || junk(name) {
                    continue;
                }
                let metadata = match entry.metadata() {
                    Ok(metadata) => metadata,
                    // Gone between being listed and looked at (a temporary file, usually).
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error),
                };
                found.files.push(WorldFile { relative, path: entry.path(), size: metadata.len(), modified: modified_ms(&metadata) });
            } else {
                found.odd.push(relative);
            }
        }
    }
    found.files.sort_by(|a, b| a.relative.cmp(&b.relative));
    found.odd.sort();
    Ok(found)
}

/// Contents being used by something in progress: cleaning up leaves them alone even though no
/// restore point lists them yet.
static HELD: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());
/// Held for as long as a clean-up takes. Letting go of contents waits for it, so what was held
/// when it began stays held until it's over.
static CLEANING: Mutex<()> = Mutex::new(());
/// The index is read, changed and written back by one at a time.
static INDEXING: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Contents being gathered for a restore point. Until it's recorded they're held here, and
/// `settle` makes sure they're really on the disk first.
#[derive(Default)]
pub(crate) struct Gathering {
    held: HashSet<String>,
    /// Folders that got new objects.
    buckets: BTreeSet<PathBuf>,
}

impl Gathering {
    fn hold(&mut self, hash: &str) {
        if self.held.insert(hash.to_string()) {
            *lock(&HELD).entry(hash.to_string()).or_default() += 1;
        }
    }

    fn settle(&mut self) -> std::io::Result<()> {
        let Some(near) = self.buckets.first().cloned() else { return Ok(()) };
        for bucket in std::mem::take(&mut self.buckets) {
            disk::sync_dir(&bucket)?;
        }
        disk::barrier(&near)
    }
}

impl Drop for Gathering {
    fn drop(&mut self) {
        if self.held.is_empty() {
            return;
        }
        let _cleaning = lock(&CLEANING);
        let mut held = lock(&HELD);
        for hash in self.held.drain() {
            if let Some(count) = held.get_mut(&hash) {
                *count -= 1;
                if *count == 0 {
                    held.remove(&hash);
                }
            }
        }
    }
}

/// What this computer knew about a world's files when its newest restore point was taken.
#[derive(Default)]
struct Known {
    entries: HashMap<String, FileEntry>,
    taken: i64,
}

impl Known {
    fn new(manifest: Manifest) -> Self {
        Self { taken: manifest.summary.created_at, entries: manifest.entries.into_iter().map(|entry| (entry.path.clone(), entry)).collect() }
    }

    /// The hash of a file that hasn't changed since, going by its size and time.
    fn hash_of(&self, file: &WorldFile) -> Option<&str> {
        let entry = self.entries.get(&file.relative)?;
        (entry.size == file.size && entry.modified == file.modified && file.modified + SETTLED_MS < self.taken).then_some(entry.hash.as_str())
    }
}

/// A world as it is now, without anything stored.
pub(crate) struct Scan {
    pub files: Vec<FileEntry>,
    /// Links and unreadable names in it, which can't go to another computer.
    pub odd: Vec<String>,
}

/// A world ready to be put back: everything it needs is written beside it, and nothing in it has
/// been touched yet.
pub(crate) struct Prepared {
    swap: Swap,
    world_dir: PathBuf,
    seen: Listing,
    /// What the world will hold, with the times its files will have here.
    entries: Vec<FileEntry>,
}

impl Prepared {
    /// Puts it in place, in one go. If something changed the world while this was being prepared,
    /// it's left as it is. Returns what the world holds then.
    pub fn place(self) -> Result<Vec<FileEntry>, SnapshotError> {
        let now = match world_files(&self.world_dir) {
            Ok(now) => now,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Listing::default(),
            Err(error) => return Err(error.into()),
        };
        if !now.same_as(&self.seen) {
            return Err(SnapshotError::Changing);
        }
        self.swap.commit()?;
        remove_empty_dirs(&self.world_dir);
        Ok(self.entries)
    }
}

impl Snapshots {
    /// `root` is the journal folder; objects and manifests go inside it.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn object_path(&self, hash: &str) -> PathBuf {
        self.root.join(OBJECTS).join(&hash[..2]).join(&hash[2..])
    }

    fn manifest_path(&self, id: &str) -> PathBuf {
        self.root.join(SNAPSHOTS).join(format!("{id}.json"))
    }

    /// Somewhere to write contents before their name is known.
    fn new_object(&self) -> std::io::Result<NewFile> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = self.root.join(OBJECTS);
        disk::create_dir_all(&dir)?;
        let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        NewFile::create(&dir.join(format!(".new-{}-{number}", std::process::id())))
    }

    /// Keeps finished contents under their hash (unless they're there already). Returns whether
    /// they were new.
    fn put_object(&self, hash: &str, object: NewFile, gathering: &mut Gathering) -> std::io::Result<bool> {
        gathering.hold(hash);
        if self.has_object(hash) {
            return Ok(false);
        }
        let target = self.object_path(hash);
        let bucket = target.parent().expect("objects have a folder").to_path_buf();
        disk::create_dir_all(&bucket)?;
        object.put(&target)?;
        gathering.buckets.insert(bucket);
        Ok(true)
    }

    /// Stores a file, reading it once: its hash is that of exactly what was stored, even if
    /// something writes to it meanwhile. Returns the hash, the size read and whether it was new.
    fn store_file(&self, source: &Path, gathering: &mut Gathering) -> std::io::Result<(String, u64, bool)> {
        let mut file = std::fs::File::open(source)?;
        let mut encoder = flate2::write::GzEncoder::new(self.new_object()?, flate2::Compression::fast());
        let mut hasher = Sha1::new();
        let mut buffer = vec![0u8; 1 << 17];
        let mut size = 0;
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            encoder.write_all(&buffer[..read])?;
            size += read as u64;
        }
        let hash = hex(&hasher.finalize());
        let new = self.put_object(&hash, encoder.finish()?, gathering)?;
        Ok((hash, size, new))
    }

    /// Whether a file's contents are in the store. (An empty one is what a power cut leaves of an
    /// object written by an older Wisp: that's not having it.)
    pub fn has_object(&self, hash: &str) -> bool {
        hash.len() == 40 && std::fs::metadata(self.object_path(hash)).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
    }

    /// Where a stored file's contents are (gzip-compressed).
    pub(crate) fn object_file(&self, hash: &str) -> PathBuf {
        self.object_path(hash)
    }

    /// Drops contents that turned out to be damaged, so that they're stored (or fetched) again
    /// instead of being trusted.
    pub(crate) fn forget_object(&self, hash: &str) {
        let _ = disk::remove_file(&self.object_path(hash));
    }

    /// Adds contents that arrive already compressed (from the sync folder), checking they really
    /// are the file `hash` names before keeping them. False when they aren't (a copy still being
    /// written by a cloud app, or a damaged one): nothing is kept then.
    pub(crate) fn import_object(&self, hash: &str, compressed: &Path, gathering: &mut Gathering) -> std::io::Result<bool> {
        gathering.hold(hash);
        if self.has_object(hash) {
            return Ok(true);
        }
        let mut object = self.new_object()?;
        if !copy_checked(hash, std::fs::File::open(compressed)?, &mut object)? {
            return Ok(false);
        }
        self.put_object(hash, object, gathering)?;
        Ok(true)
    }

    /// A restore point's file list.
    pub fn entries(&self, id: &str) -> Result<Vec<FileEntry>, SnapshotError> {
        Ok(self.load(id)?.entries)
    }

    /// The files of the world's newest restore point, by path: what lets an unchanged file skip
    /// being read again (when its size and time still match).
    fn previous(&self, instance_id: &str, world: &str) -> Known {
        self.for_world(instance_id, world).first().and_then(|latest| self.load(&latest.id).ok()).map(Known::new).unwrap_or_default()
    }

    /// The world's files as they are now, without storing anything: hashed only where they
    /// changed since its newest restore point.
    pub(crate) fn scan(&self, world_dir: &Path, instance_id: &str, world: &str) -> Result<Scan, SnapshotError> {
        let known = self.previous(instance_id, world);
        let listing = world_files(world_dir)?;
        let mut files = Vec::with_capacity(listing.files.len());
        for file in listing.files {
            let hash = match known.hash_of(&file) {
                Some(hash) => hash.to_string(),
                None => match hash_file(&file.path) {
                    Ok(hash) => hash,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(SnapshotError::Changing),
                    Err(error) => return Err(error.into()),
                },
            };
            files.push(FileEntry { path: file.relative, hash, size: file.size, modified: file.modified });
        }
        Ok(Scan { files, odd: listing.odd })
    }

    /// Stores the world as it is now. Looks at it again afterwards, and reads what changed in the
    /// meantime once more, so that what's kept is the world at one moment. Whether it managed to
    /// is the last value (the game may be running, and never hold still).
    fn take(&self, world_dir: &Path, known: Known, gathering: &mut Gathering) -> Result<(Vec<FileEntry>, u64, bool), SnapshotError> {
        let mut known = known;
        let mut added = 0;
        let mut listing = world_files(world_dir)?;
        for round in 0.. {
            let mut entries = Vec::with_capacity(listing.files.len());
            let mut steady = true;
            for file in &listing.files {
                let hash = match known.hash_of(file) {
                    Some(hash) => {
                        gathering.hold(hash);
                        self.has_object(hash).then(|| hash.to_string())
                    }
                    None => None,
                };
                let (hash, size) = match hash {
                    Some(hash) => (hash, file.size),
                    None => match self.store_file(&file.path, gathering) {
                        Ok((hash, size, new)) => {
                            added += if new { size } else { 0 };
                            (hash, size)
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                            steady = false;
                            continue;
                        }
                        Err(error) => return Err(error.into()),
                    },
                };
                entries.push(FileEntry { path: file.relative.clone(), hash, size, modified: file.modified });
            }
            let after = world_files(world_dir)?;
            steady &= after.same_as(&listing) && entries.iter().zip(&listing.files).all(|(entry, file)| entry.size == file.size);
            if steady || round == 2 {
                return Ok((entries, added, steady));
            }
            // What was just read needn't be read again unless it's one of those that changed.
            known = Known { taken: i64::MAX, entries: entries.into_iter().map(|entry| (entry.path.clone(), entry)).collect() };
            listing = after;
        }
        unreachable!("the third round returns")
    }

    /// A restore point of the world as it is now: its newest one when nothing changed since,
    /// otherwise a new one. Returns it with its files.
    pub fn current(&self, world_dir: &Path, new: NewSnapshot) -> Result<(Summary, Vec<FileEntry>), SnapshotError> {
        let latest = self.for_world(new.instance_id, new.world).into_iter().next().and_then(|latest| self.load(&latest.id).ok());
        let mut gathering = Gathering::default();
        let (entries, added, steady) = self.take(world_dir, latest.clone().map(Known::new).unwrap_or_default(), &mut gathering)?;
        if !steady {
            return Err(SnapshotError::Changing);
        }
        if let Some(latest) = latest
            && latest.entries.len() == entries.len()
            && latest.entries.iter().zip(&entries).all(|(a, b)| a.path == b.path && a.hash == b.hash)
        {
            gathering.settle()?;
            return Ok((latest.summary, latest.entries));
        }
        let summary = self.record(&new, &entries, added, &mut gathering)?;
        Ok((summary, entries))
    }

    /// Records a restore point for files whose contents are already in the store (brought from
    /// the sync folder), without reading the world.
    pub(crate) fn adopt(&self, new: NewSnapshot, entries: Vec<FileEntry>, gathering: &mut Gathering) -> Result<Summary, SnapshotError> {
        for entry in &entries {
            gathering.hold(&entry.hash);
            if !self.has_object(&entry.hash) {
                return Err(SnapshotError::Damaged(format!("{} is missing from the store", entry.path)));
            }
        }
        self.record(&new, &entries, 0, gathering)
    }

    /// Writes a restore point's manifest and adds it to the index. Everything it lists is on the
    /// disk by then.
    fn record(&self, new: &NewSnapshot, entries: &[FileEntry], added_bytes: u64, gathering: &mut Gathering) -> Result<Summary, SnapshotError> {
        gathering.settle()?;
        // The id is the hash of what the restore point says, the way a commit's is.
        let mut hasher = Sha1::new();
        hasher.update(format!("{}\0{}\0{}\0", new.instance_id, new.world, new.now).as_bytes());
        for entry in entries {
            hasher.update(format!("{}\0{}\n", entry.path, entry.hash).as_bytes());
        }
        let summary = Summary {
            id: hex(&hasher.finalize()),
            instance_id: new.instance_id.to_string(),
            world: new.world.to_string(),
            name: new.name.to_string(),
            created_at: new.now,
            reason: new.reason,
            label: new.label.clone().filter(|label| !label.trim().is_empty()),
            files: entries.len() as u32,
            total_bytes: entries.iter().map(|entry| entry.size).sum(),
            added_bytes,
        };
        let manifest = Manifest { summary: summary.clone(), entries: entries.to_vec() };
        disk::write(&self.manifest_path(&summary.id), &serde_json::to_vec(&manifest).map_err(std::io::Error::other)?)?;
        self.change_index(|summaries| {
            summaries.retain(|known| known.id != summary.id);
            summaries.push(summary.clone());
        })?;
        Ok(summary)
    }

    /// Every restore point, newest first.
    pub fn list(&self) -> Vec<Summary> {
        let mut summaries = self.read_index().unwrap_or_else(|| {
            let _indexing = lock(&INDEXING);
            self.rebuild_index()
        });
        summaries.sort_by_key(|summary| std::cmp::Reverse(summary.created_at));
        summaries
    }

    /// One world's restore points, newest first.
    pub fn for_world(&self, instance_id: &str, world: &str) -> Vec<Summary> {
        self.list()
            .into_iter()
            .filter(|summary| summary.instance_id == instance_id && summary.world == world)
            .collect()
    }

    fn read_index(&self) -> Option<Vec<Summary>> {
        let bytes = std::fs::read(self.root.join(SNAPSHOTS).join(INDEX)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn write_index(&self, summaries: &[Summary]) -> std::io::Result<()> {
        disk::write(&self.root.join(SNAPSHOTS).join(INDEX), &serde_json::to_vec(summaries).map_err(std::io::Error::other)?)
    }

    fn change_index(&self, change: impl FnOnce(&mut Vec<Summary>)) -> std::io::Result<()> {
        let _indexing = lock(&INDEXING);
        let mut summaries = self.read_index().unwrap_or_else(|| self.rebuild_index());
        change(&mut summaries);
        self.write_index(&summaries)
    }

    /// The ids of every manifest there is, listed in the index or not.
    fn manifest_ids(&self) -> std::io::Result<Vec<String>> {
        let entries = match std::fs::read_dir(self.root.join(SNAPSHOTS)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut ids = Vec::new();
        for entry in entries {
            if let Some(id) = entry?.file_name().to_str().and_then(|name| name.strip_suffix(".json"))
                && id.len() == 40
            {
                ids.push(id.to_string());
            }
        }
        Ok(ids)
    }

    /// Reads every manifest again, for when the index is missing or damaged.
    fn rebuild_index(&self) -> Vec<Summary> {
        let summaries: Vec<Summary> = self.manifest_ids().unwrap_or_default().iter().filter_map(|id| self.load(id).ok()).map(|manifest| manifest.summary).collect();
        if !summaries.is_empty() {
            let _ = self.write_index(&summaries);
        }
        summaries
    }

    fn load(&self, id: &str) -> Result<Manifest, SnapshotError> {
        if id.len() != 40 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(SnapshotError::Missing);
        }
        let bytes = match std::fs::read(self.manifest_path(id)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(SnapshotError::Missing),
            Err(error) => return Err(error.into()),
        };
        serde_json::from_slice(&bytes).map_err(|error| SnapshotError::Damaged(error.to_string()))
    }

    /// Takes a restore point of a world folder.
    pub fn create(&self, world_dir: &Path, new: NewSnapshot) -> Result<Summary, SnapshotError> {
        // Files unchanged since the world's last restore point keep their hash without a read.
        let known = self.previous(new.instance_id, new.world);
        let mut gathering = Gathering::default();
        let (entries, added, _) = self.take(world_dir, known, &mut gathering)?;
        self.record(&new, &entries, added, &mut gathering)
    }

    /// Puts a world folder back the way a restore point has it: files are rewritten where they
    /// differ, and files the restore point doesn't have are removed. It happens in one go: a crash
    /// or a full disk leaves the world as it was, or (once it has begun) is finished by `recover`.
    pub fn restore(&self, id: &str, world_dir: &Path) -> Result<Summary, SnapshotError> {
        let manifest = self.load(id)?;
        // (Its own times aren't trusted for telling what's unchanged: they may be another
        // computer's.)
        let known = self.known_besides(&manifest.summary.instance_id, &manifest.summary.world, id);
        self.prepare(world_dir, &manifest.summary.name, manifest.entries, known, &|_| Ok(()))?.place()?;
        Ok(manifest.summary)
    }

    /// Like `restore`, for files that aren't a restore point (a version from the sync folder), and
    /// only up to touching the world. `progress` is told the bytes written so far; an error from
    /// it stops everything.
    pub(crate) fn prepare_files(&self, world_dir: &Path, instance_id: &str, world: &str, name: &str, entries: Vec<FileEntry>, progress: &dyn Fn(u64) -> Result<(), SnapshotError>) -> Result<Prepared, SnapshotError> {
        self.prepare(world_dir, name, entries, self.previous(instance_id, world), progress)
    }

    fn known_besides(&self, instance_id: &str, world: &str, id: &str) -> Known {
        self.for_world(instance_id, world).into_iter().find(|summary| summary.id != id).and_then(|summary| self.load(&summary.id).ok()).map(Known::new).unwrap_or_default()
    }

    fn prepare(&self, world_dir: &Path, name: &str, entries: Vec<FileEntry>, known: Known, progress: &dyn Fn(u64) -> Result<(), SnapshotError>) -> Result<Prepared, SnapshotError> {
        // Check everything is there before doing anything.
        let mut gathering = Gathering::default();
        for entry in &entries {
            plain_path(&entry.path).map_err(|error| SnapshotError::Damaged(error.to_string()))?;
            gathering.hold(&entry.hash);
            if !self.has_object(&entry.hash) {
                return Err(SnapshotError::Damaged(format!("{} is missing from the store", entry.path)));
            }
        }
        let (Some(saves), Some(folder)) = (world_dir.parent(), world_dir.file_name().and_then(|name| name.to_str())) else {
            return Err(SnapshotError::Damaged(format!("{} isn't a world folder", world_dir.display())));
        };
        let seen = match world_files(world_dir) {
            Ok(seen) => seen,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Listing::default(),
            Err(error) => return Err(error.into()),
        };
        let wanted: HashSet<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
        let here: HashMap<&str, &WorldFile> = seen.files.iter().map(|file| (file.relative.as_str(), file)).collect();

        let mut swap = Swap::new(saves, folder, &format!("w-{}", &hex(&Sha1::digest(folder.as_bytes()))[..16]), name)?;
        for file in seen.files.iter().filter(|file| !wanted.contains(file.relative.as_str())) {
            swap.remove(&file.relative)?;
        }
        let mut written = 0;
        let mut settled = Vec::with_capacity(entries.len());
        for entry in &entries {
            // A file whose size and time are as they were at this computer's last restore point,
            // with the contents wanted now, needn't be read.
            let same = here.get(entry.path.as_str()).filter(|file| {
                file.size == entry.size && (known.hash_of(file) == Some(entry.hash.as_str()) || hash_file(&file.path).is_ok_and(|hash| hash == entry.hash))
            });
            if let Some(file) = same {
                settled.push(FileEntry { modified: file.modified, ..entry.clone() });
                continue;
            }
            let (number, path) = swap.waiting_file();
            let mut file = NewFile::create(&path)?;
            if !unpack_checked(&entry.hash, std::fs::File::open(self.object_path(&entry.hash))?, &mut file)? {
                drop(file);
                self.forget_object(&entry.hash);
                return Err(SnapshotError::Damaged(format!("what's kept of {} can't be read any more", entry.path)));
            }
            file.set_modified(entry.modified);
            file.finish()?;
            swap.put(number, &entry.path)?;
            settled.push(entry.clone());
            written += entry.size;
            progress(written)?;
        }
        drop(here);
        Ok(Prepared { swap, world_dir: world_dir.to_path_buf(), seen, entries: settled })
    }

    /// Writes some of a restore point's files out into a folder, to have a look at them.
    pub fn take_out(&self, id: &str, into: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), SnapshotError> {
        for entry in self.entries(id)?.iter().filter(|entry| wanted(&entry.path)) {
            plain_path(&entry.path).map_err(|error| SnapshotError::Damaged(error.to_string()))?;
            let path = into.join(&entry.path);
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder)?;
            }
            if !unpack_checked(&entry.hash, std::fs::File::open(self.object_path(&entry.hash))?, &mut std::fs::File::create(&path)?)? {
                return Err(SnapshotError::Damaged(format!("what's kept of {} can't be read any more", entry.path)));
            }
        }
        Ok(())
    }

    /// Deletes a restore point, then whatever only it was keeping. Returns the bytes freed.
    pub fn delete(&self, id: &str) -> Result<u64, SnapshotError> {
        self.load(id)?;
        disk::remove_file(&self.manifest_path(id))?;
        self.change_index(|summaries| summaries.retain(|summary| summary.id != id))?;
        Ok(self.collect_garbage()?)
    }

    /// Keeps the newest `keep` automatic (and sync) restore points of a world and deletes older ones.
    /// Returns the bytes freed.
    pub fn prune(&self, instance_id: &str, world: &str, keep: usize) -> Result<u64, SnapshotError> {
        let old: Vec<String> = self
            .for_world(instance_id, world)
            .into_iter()
            .filter(|summary| matches!(summary.reason, SnapshotReason::Auto | SnapshotReason::Sync))
            .skip(keep)
            .map(|summary| summary.id)
            .collect();
        if old.is_empty() {
            return Ok(0);
        }
        for id in &old {
            let _ = disk::remove_file(&self.manifest_path(id));
        }
        self.change_index(|summaries| summaries.retain(|summary| !old.contains(&summary.id)))?;
        Ok(self.collect_garbage()?)
    }

    /// Deletes objects no restore point lists. Returns the bytes freed.
    pub fn collect_garbage(&self) -> std::io::Result<u64> {
        let _cleaning = lock(&CLEANING);
        let mut referenced = HashSet::new();
        let ids = self.manifest_ids()?;
        for id in &ids {
            match self.load(id) {
                Ok(manifest) => referenced.extend(manifest.entries.into_iter().map(|entry| entry.hash)),
                Err(SnapshotError::Missing) => {}
                // Better to keep everything than to delete what a damaged manifest needed.
                Err(_) => return Ok(0),
            }
        }
        // A crash between a manifest and the index leaves the two saying different things.
        if self.read_index().is_some_and(|index| index.len() != ids.len() || index.iter().any(|summary| !ids.contains(&summary.id))) {
            let _indexing = lock(&INDEXING);
            self.rebuild_index();
        }
        let mut freed = 0;
        for bucket in std::fs::read_dir(self.root.join(OBJECTS)).into_iter().flatten().flatten() {
            if bucket.file_type().is_ok_and(|kind| kind.is_file()) {
                freed += remove_leftover(&bucket);
                continue;
            }
            let prefix = bucket.file_name().to_string_lossy().into_owned();
            for object in std::fs::read_dir(bucket.path()).into_iter().flatten().flatten() {
                let name = object.file_name().to_string_lossy().into_owned();
                let hash = format!("{prefix}{name}");
                if hash.len() != 40 {
                    freed += remove_leftover(&object);
                    continue;
                }
                let held = lock(&HELD);
                if !referenced.contains(&hash) && !held.contains_key(&hash) {
                    freed += object.metadata().map_or(0, |meta| meta.len());
                    std::fs::remove_file(object.path())?;
                }
            }
            let _ = std::fs::remove_dir(bucket.path());
        }
        Ok(freed)
    }

    /// The disk space restore points use.
    pub fn usage(&self) -> u64 {
        crate::storage::dir_size(&self.root.join(OBJECTS)) + crate::storage::dir_size(&self.root.join(SNAPSHOTS))
    }
}

/// Removes something half-written, if it's old enough that nobody can still be writing it.
fn remove_leftover(entry: &std::fs::DirEntry) -> u64 {
    let Ok(meta) = entry.metadata() else { return 0 };
    let old = meta.modified().ok().and_then(|time| time.elapsed().ok()).is_some_and(|age| age > LEFTOVER);
    if old && std::fs::remove_file(entry.path()).is_ok() { meta.len() } else { 0 }
}

/// Writes what a compressed object holds to `to`, and says whether it was the file `hash` names.
/// Errors are only ever about writing, or about reading the file itself; contents that don't
/// unpack are just not it.
pub(crate) fn unpack_checked(hash: &str, object: std::fs::File, to: &mut dyn Write) -> std::io::Result<bool> {
    let mut decoder = flate2::read::GzDecoder::new(Watched { inner: BufReader::with_capacity(1 << 17, object), failed: None });
    let mut hasher = Sha1::new();
    let mut buffer = vec![0u8; 1 << 17];
    loop {
        match decoder.read(&mut buffer) {
            Ok(0) => return Ok(hex(&hasher.finalize()) == hash),
            Ok(read) => {
                hasher.update(&buffer[..read]);
                to.write_all(&buffer[..read])?;
            }
            Err(_) => return decoder.get_mut().failed.take().map_or(Ok(false), Err),
        }
    }
}

/// Copies a compressed object as it is while checking what it holds, reading it once.
pub(crate) fn copy_checked(hash: &str, object: std::fs::File, to: &mut dyn Write) -> std::io::Result<bool> {
    struct Tee<'a> {
        from: std::fs::File,
        to: &'a mut dyn Write,
        /// Why reading or writing failed, as opposed to what was read being no good.
        failed: Option<std::io::Error>,
    }
    impl Read for Tee<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let done = self.from.read(buffer).and_then(|read| self.to.write_all(&buffer[..read]).map(|()| read));
            done.map_err(|error| {
                let told = std::io::Error::from(error.kind());
                self.failed = Some(error);
                told
            })
        }
    }
    let mut tee = BufReader::with_capacity(1 << 17, Tee { from: object, to, failed: None });
    let intact = hash_all(flate2::bufread::GzDecoder::new(&mut tee)).is_ok_and(|(found, _)| found == hash) && tee.buffer().is_empty();
    let tee = tee.get_mut();
    if let Some(error) = tee.failed.take() {
        return Err(error);
    }
    // Anything after the end of the compressed data isn't part of it.
    Ok(intact && tee.from.read(&mut [0u8; 1])? == 0)
}

/// Remembers an error from the file itself, which a decompressor would report as bad data.
struct Watched<R> {
    inner: R,
    failed: Option<std::io::Error>,
}

impl<R: Read> Read for Watched<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buffer).map_err(|error| {
            let told = std::io::Error::from(error.kind());
            self.failed = Some(error);
            told
        })
    }
}

/// Removes folders left empty (deepest first), keeping `root` itself.
fn remove_empty_dirs(root: &Path) {
    fn walk(dir: &Path, root: &Path) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                walk(&entry.path(), root);
            }
        }
        if dir != root {
            let _ = std::fs::remove_dir(dir);
        }
    }
    walk(root, root);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(store: &Snapshots, world: &Path, reason: SnapshotReason, now: i64) -> Summary {
        store
            .create(
                world,
                NewSnapshot { instance_id: "fabric", world: "New World", name: "New World", reason, label: None, now },
            )
            .unwrap()
    }

    #[test]
    fn stores_only_what_changed_and_restores_exactly() {
        let root = std::env::temp_dir().join(format!("wisp-snapshots-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let world = root.join("saves/New World");
        std::fs::create_dir_all(world.join("region")).unwrap();
        std::fs::write(world.join("level.dat"), b"level one").unwrap();
        std::fs::write(world.join("region/r.0.0.mca"), vec![7u8; 50_000]).unwrap();
        std::fs::write(world.join(SESSION_LOCK), b"locked").unwrap();
        let store = Snapshots::new(root.join("journal"));

        let first = snap(&store, &world, SnapshotReason::Auto, 1);
        assert_eq!((first.files, first.total_bytes), (2, 50_009));
        assert_eq!(first.added_bytes, 50_009);
        assert_eq!(first.id.len(), 40);

        // Only the changed file is stored again.
        std::fs::write(world.join("level.dat"), b"level two!").unwrap();
        std::fs::write(world.join("region/r.1.0.mca"), b"new region").unwrap();
        let second = snap(&store, &world, SnapshotReason::Manual, 2);
        assert_eq!(second.added_bytes, 20);
        assert_eq!(store.for_world("fabric", "New World").len(), 2);

        // Back to the first: the new region goes, level.dat comes back, the lock is left alone.
        store.restore(&first.id, &world).unwrap();
        assert_eq!(std::fs::read(world.join("level.dat")).unwrap(), b"level one");
        assert!(!world.join("region/r.1.0.mca").exists());
        assert_eq!(std::fs::read(world.join("region/r.0.0.mca")).unwrap().len(), 50_000);
        assert!(world.join(SESSION_LOCK).exists());

        // Pruning automatic ones keeps manual ones; garbage goes with what referenced it.
        snap(&store, &world, SnapshotReason::Auto, 3);
        store.prune("fabric", "New World", 1).unwrap();
        let left = store.for_world("fabric", "New World");
        assert_eq!(left.iter().map(|summary| summary.created_at).collect::<Vec<_>>(), vec![3, 2]);
        store.delete(&second.id).unwrap();
        assert_eq!(store.list().len(), 1);
        assert!(store.usage() > 0);

        // The index can be rebuilt from the manifests.
        std::fs::remove_file(root.join("journal/snapshots/index.json")).unwrap();
        assert_eq!(store.list().len(), 1);
        assert!(matches!(store.restore(&"0".repeat(40), &world), Err(SnapshotError::Missing)));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn refuses_paths_outside_the_world() {
        assert!(plain_path("../escape").is_err());
        assert!(plain_path("/etc/passwd").is_err());
        assert!(plain_path("region/r.0.0.mca").is_ok());
    }
}
