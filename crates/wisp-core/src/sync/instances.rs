//! Moving one instance each way: what it is (version, loader, mods and their configs), its packs
//! and screenshots, its options and its server list. Unlike worlds these merge: a mod added on
//! one computer and a server added on another both end up on both.
//!
//! Mods that Modrinth has are recorded by where to download them, not copied into the sync
//! folder; only jars you added yourself (and configs, which are small) take space there.
//!
//! Something this computer doesn't sync, skips, or can't make sense of right now is never taken
//! for something the player removed: it's left as the others have it. And an update goes in whole
//! or not at all: everything it needs is fetched first, then it's put in place in one go (see
//! `swap`), with what it replaces kept for a month.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::merge::{LOCAL_CONFIGS, apply_options, merge_maps, merge_servers, portable_options};
use super::remote::{Commit, ItemKind, Notes, Remote, sha1_hex};
use super::state::HashCache;
use super::worlds::{Sending, Who, ignores_case};
use super::{Fetch, FetchError, SyncError};
use crate::content::{ContentIndex, InstalledContent, safe_join};
use crate::disk::{self, NewFile};
use crate::instances::{GAME_DIR, Instance, InstanceStore, Loader, ModpackOrigin, NewInstance};
use crate::servers::{self, ListedServer};
use crate::settings::SyncPrefs;
use crate::swap::{Swap, plain_path};

/// Bigger than this and a file isn't synced (it's not a config or a mod).
const MAX_FILE: u64 = 256 * 1024 * 1024;
/// Where files an update replaced are kept, in the instance's folder, and for how long.
const REPLACED: &str = "replaced";
const REPLACED_FOR: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 60 * 60);

/// One synced file in an instance. Two are the same file when their contents are, whether or not
/// each computer found a download link for it.
#[derive(Debug, Clone, Eq, Serialize, Deserialize)]
pub struct SyncedFile {
    pub hash: String,
    pub size: u64,
    /// Where Modrinth serves it, when Modrinth has it (then it isn't copied to the sync folder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl PartialEq for SyncedFile {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
    }
}

type Files = BTreeMap<String, SyncedFile>;

/// Everything synced about an instance. A section is left out when the computer that synced
/// didn't sync that kind of thing; it's then carried over as it was.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstanceManifest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub definition: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<BTreeMap<String, InstalledContent>>,
    /// Mods and mod configs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Files>,
    /// Resource packs and shader packs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub packs: Option<Files>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshots: Option<Files>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub servers: Option<Vec<ListedServer>>,
}

impl InstanceManifest {
    /// What it holds, as one hash (maps serialize in key order, so this is stable).
    pub fn content_hash(&self) -> String {
        sha1_hex(&serde_json::to_vec(self).unwrap_or_default())
    }

    pub fn name(&self) -> Option<&str> {
        self.definition.as_ref()?.get("name")?.as_str()
    }

    pub fn file_sections(&self) -> [(&'static str, Option<&Files>); 3] {
        [("files", self.files.as_ref()), ("packs", self.packs.as_ref()), ("screenshots", self.screenshots.as_ref())]
    }

    /// Every file it lists and its size, for working out what a download costs.
    pub fn total_bytes(&self) -> u64 {
        self.file_sections().iter().filter_map(|(_, files)| *files).flat_map(|files| files.values()).map(|file| file.size).sum()
    }
}

/// The instance fields that travel (not its memory, which depends on the computer).
const DEFINITION: &[&str] = &["name", "gameVersion", "loader", "loaderVersion", "icon", "modpack", "javaMajor"];

fn definition_of(instance: &Instance) -> BTreeMap<String, serde_json::Value> {
    let value = serde_json::to_value(instance).unwrap_or_default();
    DEFINITION.iter().map(|key| (key.to_string(), value.get(*key).cloned().unwrap_or(serde_json::Value::Null))).collect()
}

/// Which folders of the game folder each section covers.
fn section_folders(section: &str) -> &'static [&'static str] {
    match section {
        "files" => &["mods", "config"],
        "packs" => &["resourcepacks", "shaderpacks"],
        _ => &["screenshots"],
    }
}

/// Files that stay out of sync: this computer's own graphics settings, and litter.
fn skipped(relative: &str, size: u64) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    name.starts_with('.')
        || matches!(name, "Thumbs.db" | "ehthumbs.db" | "desktop.ini")
        || name.ends_with(".tmp")
        || name.ends_with(".log")
        || name.ends_with(".lock")
        || name.ends_with(".part")
        || name.ends_with(".wisp-sync")
        || size > MAX_FILE
        || LOCAL_CONFIGS.iter().any(|local| local.eq_ignore_ascii_case(relative))
}

/// Jars and packs might be on Modrinth; configs and screenshots never are.
fn downloadable(path: &str) -> bool {
    path.starts_with("mods/") || path.starts_with("resourcepacks/") || path.starts_with("shaderpacks/")
}

/// The instance on this computer.
pub struct Here {
    /// What it holds, in the sections this computer syncs.
    pub manifest: InstanceManifest,
    /// Files (and folders) that are there but don't travel.
    left_out: BTreeSet<String>,
    /// options.txt or servers.dat isn't there, or can't be made sense of: that says nothing about
    /// what the player wants, so it's no change.
    no_options: bool,
    no_servers: bool,
    /// Whether Modrinth's answer covered every jar and pack (false when it couldn't be asked).
    pub resolved: bool,
}

/// The files in some folders of the game folder, by path relative to it. A folder that can't be
/// read is an error: taking it for empty would remove its files everywhere.
fn collect(game_dir: &Path, folders: &[&str], cache: &mut HashCache, left_out: &mut BTreeSet<String>) -> std::io::Result<Files> {
    let gone = |error: &std::io::Error| error.kind() == std::io::ErrorKind::NotFound;
    let mut files = Files::new();
    let mut pending: Vec<String> = folders.iter().map(|folder| folder.to_string()).collect();
    while let Some(folder) = pending.pop() {
        let entries = match std::fs::read_dir(game_dir.join(&folder)) {
            Ok(entries) => entries,
            Err(error) if gone(&error) => continue,
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name();
            // A name that isn't text, or that would mean a folder elsewhere, can't travel.
            let Some(name) = name.to_str().filter(|name| !name.contains('\\')) else { continue };
            let relative = format!("{folder}/{name}");
            if kind.is_dir() {
                pending.push(relative);
                continue;
            }
            let size = match entry.metadata() {
                Ok(meta) => meta.len(),
                Err(error) if gone(&error) => continue,
                Err(error) => return Err(error),
            };
            // (A link to a file or folder elsewhere is this computer's own arrangement.)
            if !kind.is_file() || skipped(&relative, size) {
                left_out.insert(relative);
                continue;
            }
            match cache.hash(&entry.path()) {
                Ok((hash, size)) => files.insert(relative, SyncedFile { hash, size, url: None }),
                Err(error) if gone(&error) => continue,
                Err(error) => return Err(error),
            };
        }
    }
    Ok(files)
}

/// Looks at the instance on this computer. Download links are filled in for files Modrinth has
/// (asking it once for any not seen before).
pub fn look(instance: &Instance, instance_dir: &Path, prefs: &SyncPrefs, cache: &mut HashCache, known: &mut BTreeMap<String, Option<String>>, fetch: &dyn Fetch) -> Result<Here, SyncError> {
    let game_dir = instance_dir.join(GAME_DIR);
    // Resting: its mods are away, not removed.
    if crate::resting::is_resting(instance_dir) {
        return Err(SyncError::Changing);
    }
    let mut here = Here { manifest: InstanceManifest::default(), left_out: BTreeSet::new(), no_options: false, no_servers: false, resolved: true };
    let manifest = &mut here.manifest;
    if prefs.instances {
        manifest.definition = Some(definition_of(instance));
        manifest.content = Some(ContentIndex::new(instance_dir).list().into_iter().map(|item| (item.file.clone(), item)).collect());
        manifest.files = Some(collect(&game_dir, section_folders("files"), cache, &mut here.left_out)?);
    }
    if prefs.resource_packs {
        manifest.packs = Some(collect(&game_dir, section_folders("packs"), cache, &mut here.left_out)?);
    }
    if prefs.screenshots {
        manifest.screenshots = Some(collect(&game_dir, section_folders("screenshots"), cache, &mut here.left_out)?);
    }
    if prefs.options {
        let options = match std::fs::read(game_dir.join("options.txt")) {
            Ok(bytes) => portable_options(&String::from_utf8_lossy(&bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(error.into()),
        };
        here.no_options = options.is_empty();
        manifest.options = Some(options);
    }
    if prefs.servers {
        let listed = match servers::read_listed(&game_dir) {
            Ok(listed) => listed,
            Err(servers::ServerError::Io(error)) => return Err(error.into()),
            Err(_) => None,
        };
        here.no_servers = listed.is_none();
        manifest.servers = Some(listed.unwrap_or_default());
    }
    let unknown: Vec<String> = [&manifest.files, &manifest.packs]
        .into_iter()
        .flatten()
        .flat_map(|files| files.iter())
        .filter(|(path, file)| downloadable(path) && !known.contains_key(&file.hash))
        .map(|(_, file)| file.hash.clone())
        .collect();
    if !unknown.is_empty() {
        match fetch.known(&unknown) {
            Some(found) => {
                for hash in unknown {
                    let url = found.get(&hash).cloned();
                    known.insert(hash, url);
                }
            }
            None => here.resolved = false,
        }
    }
    for files in [&mut manifest.files, &mut manifest.packs].into_iter().flatten() {
        for (path, file) in files.iter_mut() {
            if downloadable(path) {
                file.url = known.get(&file.hash).cloned().flatten();
            }
        }
    }
    // Deleted (or moved) while it was being looked at: what was seen may be half of it.
    if !instance_dir.join("instance.json").is_file() || crate::resting::is_resting(instance_dir) {
        return Err(SyncError::Changing);
    }
    Ok(here)
}

/// Files of a version that this computer leaves exactly as the others have them.
#[derive(Default)]
pub struct Carried {
    files: Files,
    packs: Files,
    screenshots: Files,
}

impl Here {
    /// What this computer has to say in a merge: what it holds, and for anything it has no
    /// opinion on, what it was at the last sync.
    fn says(&self, base: &InstanceManifest) -> InstanceManifest {
        let mut says = self.manifest.clone();
        if self.no_options {
            says.options = says.options.map(|_| base.options.clone().unwrap_or_default());
        }
        if self.no_servers {
            says.servers = says.servers.map(|_| base.servers.clone().unwrap_or_default());
        }
        says
    }

    /// Splits off what this computer leaves alone in a version from elsewhere: files it skips
    /// itself, ones it can't have by that name, and all but one of those whose names are the same
    /// to its disk.
    fn carry(&self, version: &mut InstanceManifest, one_case: bool) -> Carried {
        let left_out = |path: &str| self.left_out.iter().any(|left| path == left || path.strip_prefix(left.as_str()).is_some_and(|rest| rest.starts_with('/')));
        let mut carried = Carried::default();
        for (ours, theirs, aside) in [
            (&self.manifest.files, &mut version.files, &mut carried.files),
            (&self.manifest.packs, &mut version.packs, &mut carried.packs),
            (&self.manifest.screenshots, &mut version.screenshots, &mut carried.screenshots),
        ] {
            let (Some(ours), Some(theirs)) = (ours, theirs) else { continue };
            let mut names: HashMap<String, String> = HashMap::new();
            if one_case {
                for path in theirs.keys() {
                    let name = names.entry(path.to_lowercase()).or_insert_with(|| path.clone());
                    if ours.contains_key(path) {
                        *name = path.clone();
                    }
                }
            }
            theirs.retain(|path, file| {
                let twin = one_case && names.get(&path.to_lowercase()).is_some_and(|kept| kept != path);
                let leave = twin || skipped(path, file.size) || left_out(path) || plain_path(path).is_err();
                if leave {
                    aside.insert(path.clone(), file.clone());
                }
                !leave
            });
        }
        carried
    }

    /// What everyone should have, given what's here, what both had at the last sync (`base`, when
    /// there was one) and what the cloud has. The second value is the same without what this
    /// computer leaves alone: what it should have itself.
    pub fn settle(&self, base: Option<&InstanceManifest>, theirs: Option<&InstanceManifest>, game_dir: &Path) -> (InstanceManifest, InstanceManifest) {
        let one_case = ignores_case(game_dir);
        let mut before = base.cloned().unwrap_or_default();
        let ours = self.says(&before);
        let Some(theirs) = theirs else { return (ours.clone(), ours) };
        let mut theirs = theirs.clone();
        let carried = self.carry(&mut theirs, one_case);
        for (section, aside) in [(&mut before.files, &carried.files), (&mut before.packs, &carried.packs), (&mut before.screenshots, &carried.screenshots)] {
            if let Some(files) = section {
                files.retain(|path, _| !aside.contains_key(path));
            }
        }
        // First meeting of two copies: the cloud's wins where they differ; after that, this
        // computer's changes are the newer ones.
        let mine = merge(&before, &ours, &theirs, base.is_some());
        let mut everyone = mine.clone();
        for (section, aside) in [(&mut everyone.files, carried.files), (&mut everyone.packs, carried.packs), (&mut everyone.screenshots, carried.screenshots)] {
            if let Some(files) = section {
                files.extend(aside);
            }
        }
        match_content(&mut everyone);
        (everyone, mine)
    }

    /// Where this computer has some contents, for putting them (back) in the folder.
    pub fn sources(&self, game_dir: &Path) -> HashMap<&str, PathBuf> {
        self.manifest.file_sections().into_iter().filter_map(|(_, files)| files).flatten().filter_map(|(path, file)| Some((file.hash.as_str(), safe_join(game_dir, path)?))).collect()
    }
}

/// What the next merge should take as "before": this version, but for sections this computer
/// doesn't sync, what it was. (Otherwise, turning one on would look like the player had removed
/// everything the others have in it.)
pub fn next_base(prefs: &SyncPrefs, was: Option<InstanceManifest>, now: &InstanceManifest) -> InstanceManifest {
    fn pick<T: Clone>(synced: bool, now: &Option<T>, was: Option<T>) -> Option<T> {
        if synced { now.clone() } else { was }
    }
    let was = was.unwrap_or_default();
    InstanceManifest {
        definition: pick(prefs.instances, &now.definition, was.definition),
        content: pick(prefs.instances, &now.content, was.content),
        files: pick(prefs.instances, &now.files, was.files),
        packs: pick(prefs.resource_packs, &now.packs, was.packs),
        screenshots: pick(prefs.screenshots, &now.screenshots, was.screenshots),
        options: pick(prefs.options, &now.options, was.options),
        servers: pick(prefs.servers, &now.servers, was.servers),
    }
}

/// An instance that isn't here yet: nothing in any section this computer syncs.
pub fn nothing_here(prefs: &SyncPrefs) -> Here {
    fn empty<T: Default>(synced: bool) -> Option<T> {
        synced.then(T::default)
    }
    Here {
        manifest: InstanceManifest {
            definition: empty(prefs.instances),
            content: empty(prefs.instances),
            files: empty(prefs.instances),
            packs: empty(prefs.resource_packs),
            screenshots: empty(prefs.screenshots),
            options: empty(prefs.options),
            servers: empty(prefs.servers),
        },
        left_out: BTreeSet::new(),
        no_options: true,
        no_servers: true,
        resolved: true,
    }
}

fn section<T: Clone>(base: &Option<T>, ours: &Option<T>, theirs: &Option<T>, empty: T, merge: impl Fn(&T, &T, &T) -> T) -> Option<T> {
    match (ours, theirs) {
        (None, None) => None,
        (None, Some(theirs)) => Some(theirs.clone()),
        (Some(ours), None) => Some(ours.clone()),
        (Some(ours), Some(theirs)) => Some(merge(base.as_ref().unwrap_or(&empty), ours, theirs)),
    }
}

/// Merges two versions of an instance against the version they both came from. Where both
/// changed the same thing, ours wins if `prefer_ours`.
pub fn merge(base: &InstanceManifest, ours: &InstanceManifest, theirs: &InstanceManifest, prefer_ours: bool) -> InstanceManifest {
    let maps = |b: &BTreeMap<String, _>, o: &BTreeMap<String, _>, t: &BTreeMap<String, _>| merge_maps(b, o, t, prefer_ours);
    let mut merged = InstanceManifest {
        definition: section(&base.definition, &ours.definition, &theirs.definition, BTreeMap::new(), |b, o, t| merge_maps(b, o, t, prefer_ours)),
        content: section(&base.content, &ours.content, &theirs.content, BTreeMap::new(), |b, o, t| merge_maps(b, o, t, prefer_ours)),
        files: section(&base.files, &ours.files, &theirs.files, Files::new(), maps),
        packs: section(&base.packs, &ours.packs, &theirs.packs, Files::new(), maps),
        screenshots: section(&base.screenshots, &ours.screenshots, &theirs.screenshots, Files::new(), maps),
        options: section(&base.options, &ours.options, &theirs.options, BTreeMap::new(), |b, o, t| merge_maps(b, o, t, prefer_ours)),
        servers: section(&base.servers, &ours.servers, &theirs.servers, Vec::new(), |b, o, t| merge_servers(b, o, t, prefer_ours)),
    };
    // A merged-in file keeps whichever side's download link it has.
    for (merged_files, sources) in [
        (&mut merged.files, [&ours.files, &theirs.files]),
        (&mut merged.packs, [&ours.packs, &theirs.packs]),
    ] {
        if let Some(files) = merged_files {
            for (path, file) in files.iter_mut() {
                if file.url.is_none() {
                    file.url = sources.iter().filter_map(|source| source.as_ref()?.get(path)).find(|other| other.hash == file.hash).and_then(|other| other.url.clone());
                }
            }
        }
    }
    match_content(&mut merged);
    merged
}

/// Drops content records of files that aren't there any more, where it's known which are.
fn match_content(manifest: &mut InstanceManifest) {
    let Some(content) = &mut manifest.content else { return };
    content.retain(|file, item| {
        let section = if file.starts_with("mods/") || file.starts_with("config/") {
            &manifest.files
        } else if file.starts_with("resourcepacks/") || file.starts_with("shaderpacks/") {
            &manifest.packs
        } else {
            return true;
        };
        item.world.is_some() || section.as_ref().is_none_or(|files| files.contains_key(file))
    });
}

// ── Making the instance here match ──

/// What has to change on this computer.
#[derive(Default)]
pub struct Changes {
    fetch: Vec<(String, SyncedFile)>,
    remove: Vec<String>,
    definition: bool,
    content: bool,
    options: bool,
    servers: bool,
}

impl Changes {
    /// From what's here to `want`, in the sections this computer syncs.
    pub fn between(here: &Here, want: &InstanceManifest) -> Self {
        fn differ<T: PartialEq>(now: &Option<T>, want: &Option<T>) -> bool {
            matches!((now, want), (Some(now), Some(want)) if now != want)
        }
        let now = &here.manifest;
        let mut changes = Self {
            definition: differ(&now.definition, &want.definition),
            content: differ(&now.content, &want.content),
            options: differ(&now.options, &want.options),
            servers: differ(&now.servers, &want.servers),
            ..Self::default()
        };
        for ((_, now), (_, want)) in now.file_sections().into_iter().zip(want.file_sections()) {
            let (Some(now), Some(want)) = (now, want) else { continue };
            changes.fetch.extend(want.iter().filter(|(path, file)| now.get(*path) != Some(file)).map(|(path, file)| (path.clone(), file.clone())));
            changes.remove.extend(now.keys().filter(|path| !want.contains_key(*path)).cloned());
        }
        changes
    }

    pub fn any(&self) -> bool {
        self.definition || self.content || self.options || self.servers || !self.fetch.is_empty() || !self.remove.is_empty()
    }
}

/// An update's files, as far as they could be had.
#[derive(Default)]
pub struct Gathered {
    /// Where each downloaded file waits, by hash; the others come from the sync folder.
    downloaded: HashMap<String, PathBuf>,
    /// Contents that can't be had yet (still arriving in the sync folder, or offline).
    pub waiting: Vec<String>,
    /// The ones among them that Modrinth listed but doesn't serve any more: a computer that has
    /// them is asked to copy them into the sync folder instead.
    pub gone: Vec<String>,
}

/// Gets hold of everything an update needs, without touching the instance. What's downloaded
/// stays in `downloads` until it's used, so waiting for one file doesn't mean fetching the others
/// again.
pub fn gather(changes: &Changes, remote: &Remote, fetch: &dyn Fetch, downloads: &Path, free: Option<u64>, progress: &dyn Fn(u64, u64) -> Result<(), SyncError>) -> Result<Gathered, SyncError> {
    let mut gathered = Gathered::default();
    let total: u64 = changes.fetch.iter().map(|(_, file)| file.size).sum();
    let room = total * 2 + 64 * 1024 * 1024;
    if let Some(free) = free.filter(|free| total > 0 && *free < room) {
        return Err(SyncError::NoRoom { needed: room, free });
    }
    let mut done = 0;
    let mut seen = HashSet::new();
    progress(0, total)?;
    for (_, file) in changes.fetch.iter().filter(|(_, file)| seen.insert(file.hash.clone())) {
        let kept = downloads.join(&file.hash);
        let have = match &file.url {
            Some(_) if crate::snapshots::hash_file(&kept).is_ok_and(|hash| hash == file.hash) => {
                gathered.downloaded.insert(file.hash.clone(), kept);
                true
            }
            Some(url) => match fetch.download(url, &file.hash, &kept) {
                Ok(()) => {
                    gathered.downloaded.insert(file.hash.clone(), kept);
                    true
                }
                Err(_) if remote.has_whole(&file.hash, file.size) => true,
                Err(FetchError::Gone) => {
                    gathered.gone.push(file.hash.clone());
                    false
                }
                Err(FetchError::Unreachable) => false,
            },
            None => remote.has_whole(&file.hash, file.size),
        };
        if have {
            done += file.size;
        } else {
            remote.ask_cloud_for(&file.hash);
            gathered.waiting.push(file.hash.clone());
        }
        progress(done, total)?;
    }
    Ok(gathered)
}

/// How putting an update in place went.
pub enum Placed {
    Done,
    /// These contents turned out not to be (all) in the folder. Nothing was touched.
    Waiting(Vec<String>),
    /// The game started meanwhile. Nothing was touched.
    Playing,
}

/// Makes the instance on this computer match `want`, in one go: a crash or a full disk leaves it
/// as it was, or (once it has begun) is finished by `recover`. `hold` runs the last step while the
/// instance can't be started, or says it's being played.
#[allow(clippy::too_many_arguments)]
pub fn place(store: &InstanceStore, instance_id: &str, here: &Here, want: &InstanceManifest, changes: &Changes, gathered: &Gathered, remote: &Remote, cache: &mut HashCache, hold: &dyn Fn(&mut dyn FnMut()) -> bool, now: i64) -> Result<Placed, SyncError> {
    let dir = store.dir_of(instance_id).ok_or_else(|| SyncError::Other("that instance is gone".into()))?;
    let game_dir = dir.join(GAME_DIR);
    let inside = |path: &str| format!("{GAME_DIR}/{path}");
    let mut swap = Swap::new(&dir, "", "instance", want.name().unwrap_or(instance_id))?;
    swap.keep_replaced_in(format!("{REPLACED}/{}", stamp(now)));
    let was = |path: &str| here.manifest.file_sections().into_iter().find_map(|(_, files)| files?.get(path));
    // What Modrinth can give back needn't be kept.
    let replacing = |swap: &mut Swap, path: &str| {
        if was(path).is_some_and(|file| file.url.is_some()) {
            swap.no_need_to_keep(&inside(path));
        }
    };

    let mut missing = Vec::new();
    for (path, file) in &changes.fetch {
        replacing(&mut swap, path);
        let (number, waiting) = swap.waiting_file();
        if let Some(downloaded) = gathered.downloaded.get(&file.hash) {
            disk::copy(downloaded, &waiting)?;
        } else {
            let mut fresh = NewFile::create(&waiting)?;
            if !remote.unpack(&file.hash, &mut fresh)? {
                missing.push(file.hash.clone());
                continue;
            }
            fresh.finish()?;
        }
        swap.put(number, &inside(path))?;
    }
    if !missing.is_empty() {
        return Ok(Placed::Waiting(missing));
    }
    for path in &changes.remove {
        replacing(&mut swap, path);
        swap.remove(&inside(path))?;
    }
    if changes.content
        && let Some(content) = &want.content
    {
        swap.no_need_to_keep("content.json");
        swap.put_bytes("content.json", &serde_json::to_vec_pretty(&content.values().collect::<Vec<_>>()).map_err(std::io::Error::other)?)?;
    }
    let read = |name: &str| match std::fs::read(game_dir.join(name)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    };
    let (options, servers) = (read("options.txt")?, read("servers.dat")?);
    if changes.options
        && let Some(want) = &want.options
    {
        let text = options.as_deref().map(String::from_utf8_lossy).unwrap_or_default();
        swap.put_bytes(&inside("options.txt"), apply_options(&text, want).as_bytes())?;
    }
    if changes.servers
        && let Some(want) = &want.servers
    {
        // (A list that can't be read is replaced, and kept as it was.)
        let bytes = servers::listed_as(servers.as_deref().filter(|_| !here.no_servers), want).map_err(|error| SyncError::Other(error.to_string()))?;
        swap.put_bytes(&inside("servers.dat"), &bytes)?;
    }

    // Whether everything it's about to replace is still what was looked at.
    let mut unchanged = || -> std::io::Result<bool> {
        for path in changes.fetch.iter().map(|(path, _)| path).chain(&changes.remove) {
            let now = match cache.hash(&game_dir.join(plain_path(path)?)) {
                Ok((hash, _)) => Some(hash),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            // (On a disk where Pack.zip and pack.zip are one file, the other spelling is it.)
            let other_spelling = || changes.remove.iter().find(|other| other.to_lowercase() == path.to_lowercase()).and_then(|other| was(other));
            if now.as_ref() != was(path).or_else(other_spelling).map(|file| &file.hash) && !(now.is_none() && was(path).is_none()) {
                return Ok(false);
            }
        }
        Ok(read("options.txt")? == options && read("servers.dat")? == servers)
    };

    let mut swap = Some(swap);
    let mut done: Option<Result<bool, SyncError>> = None;
    let held = hold(&mut || {
        let mut go = || -> Result<bool, SyncError> {
            let Some(mut swap) = swap.take() else { return Ok(false) };
            if !unchanged()? {
                return Err(SyncError::Changing);
            }
            // The rest of what Wisp knows about the instance may change at any time, so its file is
            // read and replaced while nothing else can.
            let _changing = crate::instances::changing();
            if changes.definition
                && let Some(want) = &want.definition
            {
                let mut value = serde_json::to_value(store.get(instance_id).ok_or(SyncError::Changing)?).map_err(std::io::Error::other)?;
                if let Some(object) = value.as_object_mut() {
                    object.extend(want.iter().map(|(key, field)| (key.clone(), field.clone())));
                }
                let updated: Instance = serde_json::from_value(value).map_err(|error| SyncError::Other(format!("its details can't be used here: {error}")))?;
                swap.no_need_to_keep("instance.json");
                swap.put_bytes("instance.json", &serde_json::to_vec_pretty(&updated).map_err(std::io::Error::other)?)?;
            }
            swap.commit()?;
            Ok(true)
        };
        done = Some(go());
    });
    match done.filter(|_| held) {
        None => return Ok(Placed::Playing),
        Some(result) => result?,
    };
    for downloaded in gathered.downloaded.values() {
        let _ = std::fs::remove_file(downloaded);
    }
    clear_replaced(&dir);
    Ok(Placed::Done)
}

/// Lets go of replaced files after a month.
fn clear_replaced(instance_dir: &Path) {
    let replaced = instance_dir.join(REPLACED);
    for entry in std::fs::read_dir(&replaced).into_iter().flatten().flatten() {
        if entry.metadata().and_then(|meta| meta.modified()).ok().and_then(|time| time.elapsed().ok()).is_some_and(|age| age > REPLACED_FOR) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let _ = std::fs::remove_dir(replaced);
}

/// A moment as a folder name: "2026-12-22 14.30.05" (UTC).
fn stamp(now: i64) -> String {
    let seconds = now.div_euclid(1000);
    let (days, time) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Days since 1970 to a date, by counting in 400-year cycles from 1 March of year 0.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}.{:02}.{:02}", time / 3600, time / 60 % 60, time % 60)
}

// ── Sending it ──

fn stored(manifest: &InstanceManifest, notes: &Notes) -> Result<Vec<u8>, SyncError> {
    #[derive(Serialize)]
    struct Stored<'a> {
        #[serde(flatten)]
        manifest: &'a InstanceManifest,
        #[serde(flatten)]
        notes: &'a Notes,
    }
    Ok(serde_json::to_vec(&Stored { manifest, notes }).map_err(std::io::Error::other)?)
}

fn described(manifest: &InstanceManifest, like: Commit) -> Commit {
    Commit {
        name: manifest.name().unwrap_or("Instance").to_string(),
        content: manifest.content_hash(),
        files: manifest.file_sections().iter().filter_map(|(_, files)| *files).map(|files| files.len() as u32).sum(),
        bytes: manifest.total_bytes(),
        ..like
    }
    .named()
}

/// Puts everything an instance version needs in the folder: this computer's files that aren't
/// there (and that can't be downloaded from Modrinth), then the manifest.
#[allow(clippy::too_many_arguments)]
pub fn prepare_upload(remote: &Remote, game_dir: &Path, key: &str, sync_id: &str, here: &Here, version: &InstanceManifest, parents: Vec<String>, notes: &Notes, who: &Who, progress: &dyn Fn(u64, u64) -> Result<(), SyncError>) -> Result<Sending, SyncError> {
    let mut seen = HashSet::new();
    let mut needed: Vec<(&String, &SyncedFile)> = Vec::new();
    for ((_, ours), (_, files)) in here.manifest.file_sections().into_iter().zip(version.file_sections()) {
        let (Some(ours), Some(files)) = (ours, files) else { continue };
        // (What isn't this computer's came from the folder in the first place.)
        needed.extend(files.iter().filter(|(path, file)| ours.get(*path) == Some(file) && file.url.is_none() && seen.insert(&file.hash) && !remote.has_whole(&file.hash, file.size)));
    }
    let total: u64 = needed.iter().map(|(_, file)| file.size).sum();
    let mut done = 0;
    progress(0, total)?;
    for (path, file) in needed {
        let source = safe_join(game_dir, path).ok_or(SyncError::Changing)?;
        // It may have changed since it was looked at; then the next sync sends the new one.
        match remote.put_file(&file.hash, &source) {
            Ok(true) => {}
            Ok(false) => return Err(SyncError::Changing),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(SyncError::Changing),
            Err(error) => return Err(SyncError::folder(error)),
        }
        done += file.size;
        progress(done, total)?;
    }
    let manifest = stored(version, notes)?;
    let commit = described(
        version,
        Commit {
            id: String::new(),
            item: key.to_string(),
            kind: ItemKind::Instance,
            parents,
            device: who.device.to_string(),
            device_name: who.device_name.to_string(),
            at: who.now,
            instance: sync_id.to_string(),
            world: None,
            name: String::new(),
            manifest: remote.put_bytes(&manifest).map_err(SyncError::folder)?,
            content: String::new(),
            files: 0,
            bytes: 0,
            removed: false,
        },
    );
    Ok(Sending { commit, manifest })
}

/// A commit that ties several branches back together with what they merge to. Every computer
/// that ties the same ones makes the very same commit, so they never answer each other.
pub fn join(remote: &Remote, heads: &[Commit], version: &InstanceManifest, ancestors: Vec<String>) -> Result<Sending, SyncError> {
    let newest = heads.iter().max_by(|a, b| a.at.cmp(&b.at).then_with(|| b.id.cmp(&a.id))).ok_or(SyncError::Changing)?;
    let mut parents: Vec<String> = heads.iter().map(|commit| commit.id.clone()).collect();
    parents.sort();
    let manifest = stored(version, &Notes { ancestors: Some(ancestors), ..Notes::default() })?;
    let commit = described(version, Commit { parents, at: newest.at + 1, manifest: remote.put_bytes(&manifest).map_err(SyncError::folder)?, ..newest.clone() });
    Ok(Sending { commit, manifest })
}

/// Makes a new instance on this computer for one that came from another, from its definition.
pub fn create_from(store: &InstanceStore, sync_id: &str, manifest: &InstanceManifest, now: i64) -> Result<Instance, SyncError> {
    let definition = manifest.definition.as_ref().ok_or_else(|| SyncError::Other("the instance's details didn't sync".into()))?;
    let text = |key: &str| definition.get(key).and_then(|value| value.as_str()).map(String::from);
    let loader: Loader = definition.get("loader").cloned().and_then(|value| serde_json::from_value(value).ok()).unwrap_or(Loader::Vanilla);
    let modpack: Option<ModpackOrigin> = definition.get("modpack").cloned().and_then(|value| serde_json::from_value(value).ok());
    let request = NewInstance {
        name: text("name").unwrap_or_else(|| "Synced instance".into()),
        game_version: text("gameVersion").ok_or_else(|| SyncError::Other("the instance has no game version".into()))?,
        loader,
        loader_version: text("loaderVersion"),
        icon: text("icon"),
    };
    let loader_version = request.loader_version.clone();
    let instance = store.create_with(request, loader_version, modpack, now).map_err(|error| SyncError::Other(error.to_string()))?;
    let java_major = definition.get("javaMajor").and_then(|value| value.as_u64()).map(|major| major as u32);
    store
        .update(&instance.id, |instance| {
            instance.sync_id = Some(sync_id.to_string());
            instance.java_major = java_major;
        })
        .map_err(|error| SyncError::Other(error.to_string()))
}

/// Which file hashes a manifest needs from the sync folder (for tidying it).
pub fn stored_hashes(manifest: &InstanceManifest) -> Vec<String> {
    manifest.file_sections().iter().filter_map(|(_, files)| *files).flat_map(|files| files.values()).filter(|file| file.url.is_none()).map(|file| file.hash.clone()).collect()
}

/// A local instance that looks like the same one as a synced one: same name, version and loader.
pub fn looks_like(instance: &Instance, manifest: &InstanceManifest) -> bool {
    let Some(definition) = &manifest.definition else { return false };
    let mine = definition_of(instance);
    ["name", "gameVersion", "loader"].iter().all(|key| mine.get(*key) == definition.get(*key))
}

/// Download links by hash, gathered from manifests (so a link found by one computer is reused).
pub fn links(manifest: &InstanceManifest) -> HashMap<String, String> {
    manifest
        .file_sections()
        .iter()
        .filter_map(|(_, files)| *files)
        .flat_map(|files| files.values())
        .filter_map(|file| Some((file.hash.clone(), file.url.clone()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(hash: &str, url: Option<&str>) -> SyncedFile {
        SyncedFile { hash: hash.into(), size: 1, url: url.map(String::from) }
    }

    #[test]
    fn sections_one_side_skips_are_carried_over() {
        let base = InstanceManifest { options: Some(BTreeMap::from([("fov".into(), "0.5".into())])), ..Default::default() };
        // This computer doesn't sync options; the cloud's stay as they are.
        let ours = InstanceManifest { files: Some(Files::from([("mods/a.jar".into(), file("aa", None))])), ..Default::default() };
        let theirs = InstanceManifest { options: Some(BTreeMap::from([("fov".into(), "0.8".into())])), files: Some(Files::new()), ..Default::default() };
        let merged = merge(&base, &ours, &theirs, true);
        assert_eq!(merged.options.unwrap()["fov"], "0.8");
        assert!(merged.files.unwrap().contains_key("mods/a.jar"));
    }

    #[test]
    fn files_merge_and_keep_download_links() {
        let base = InstanceManifest { files: Some(Files::from([("mods/old.jar".into(), file("o", None))])), ..Default::default() };
        let ours = InstanceManifest { files: Some(Files::from([("mods/old.jar".into(), file("o", None)), ("mods/mine.jar".into(), file("m", None))])), ..Default::default() };
        let theirs = InstanceManifest { files: Some(Files::from([("mods/theirs.jar".into(), file("t", Some("https://cdn.modrinth.com/t.jar")))])), ..Default::default() };
        let merged = merge(&base, &ours, &theirs, true).files.unwrap();
        // old.jar was removed over there, each side added one.
        assert_eq!(merged.keys().cloned().collect::<Vec<_>>(), vec!["mods/mine.jar".to_string(), "mods/theirs.jar".to_string()]);
        assert_eq!(merged["mods/theirs.jar"].url.as_deref(), Some("https://cdn.modrinth.com/t.jar"));
        // A link found by only one computer doesn't make the files differ.
        assert_eq!(file("x", None), file("x", Some("https://cdn.modrinth.com/x.jar")));
    }

    #[test]
    fn local_graphics_configs_and_junk_are_skipped() {
        assert!(skipped("config/sodium-options.json", 10));
        assert!(skipped("config/.DS_Store", 10));
        assert!(skipped("mods/huge.jar", MAX_FILE + 1));
        assert!(!skipped("config/jei/jei-client.ini", 10));
    }

    fn here(manifest: InstanceManifest) -> Here {
        Here { manifest, left_out: BTreeSet::new(), no_options: false, no_servers: false, resolved: true }
    }

    fn files(list: &[(&str, &str)]) -> Option<Files> {
        Some(list.iter().map(|(path, hash)| (path.to_string(), file(hash, None))).collect())
    }

    #[test]
    fn what_this_computer_leaves_out_stays_as_the_others_have_it() {
        let nowhere = Path::new("/");
        let all = InstanceManifest { files: files(&[("mods/a.jar", "a"), ("config/big.bin", "b"), ("config/sodium-options.json", "s"), ("mods/linked/x.jar", "x")]), ..Default::default() };
        let mut mine = here(InstanceManifest { files: files(&[("mods/a.jar", "a"), ("mods/new.jar", "n")]), ..Default::default() });
        mine.left_out = BTreeSet::from(["config/big.bin".to_string(), "mods/linked".to_string()]);
        let (everyone, wanted) = mine.settle(Some(&all), Some(&all), nowhere);
        assert_eq!(everyone.files, files(&[("mods/a.jar", "a"), ("mods/new.jar", "n"), ("config/big.bin", "b"), ("config/sodium-options.json", "s"), ("mods/linked/x.jar", "x")]));
        assert_eq!(wanted.files, files(&[("mods/a.jar", "a"), ("mods/new.jar", "n")]));
        assert!(!Changes::between(&mine, &wanted).any());
        // No options.txt or server list here is no opinion on them.
        let base = InstanceManifest { options: Some(BTreeMap::from([("fov".into(), "0.5".into())])), ..Default::default() };
        let mut fresh = here(InstanceManifest { options: Some(BTreeMap::new()), ..Default::default() });
        fresh.no_options = true;
        let (everyone, wanted) = fresh.settle(Some(&base), Some(&base), nowhere);
        assert_eq!(everyone.options, base.options);
        assert!(Changes::between(&fresh, &wanted).options);
    }

    #[test]
    fn a_section_switched_on_later_removes_nothing() {
        let cloud = InstanceManifest { screenshots: files(&[("screenshots/1.png", "1")]), files: files(&[]), ..Default::default() };
        let without = SyncPrefs { screenshots: false, ..SyncPrefs::default() };
        let base = next_base(&without, None, &cloud);
        assert_eq!(base.screenshots, None);
        let with = here(InstanceManifest { files: files(&[]), screenshots: files(&[("screenshots/2.png", "2")]), ..Default::default() });
        let (everyone, _) = with.settle(Some(&base), Some(&cloud), Path::new("/"));
        assert_eq!(everyone.screenshots, files(&[("screenshots/1.png", "1"), ("screenshots/2.png", "2")]));
    }

    #[test]
    fn records_of_packs_stay_while_the_packs_do() {
        let record = |file: &str| -> InstalledContent { serde_json::from_value(serde_json::json!({ "projectId": "p", "versionId": "v", "title": "T", "projectType": "resourcepack", "file": file, "versionNumber": "1", "iconUrl": null })).unwrap() };
        let content: BTreeMap<String, InstalledContent> = ["mods/a.jar", "mods/gone.jar", "resourcepacks/p.zip", "shaderpacks/gone.zip"].into_iter().map(|file| (file.to_string(), record(file))).collect();
        let version = InstanceManifest { content: Some(content), files: files(&[("mods/a.jar", "a")]), packs: files(&[("resourcepacks/p.zip", "p")]), ..Default::default() };
        let merged = merge(&version, &version, &version, true);
        assert_eq!(merged.content.unwrap().into_keys().collect::<Vec<_>>(), ["mods/a.jar", "resourcepacks/p.zip"]);
        // Packs aren't synced here: there's no telling, so their records stay.
        let merged = merge(&version, &version, &InstanceManifest { packs: None, ..version.clone() }, true);
        assert_eq!(merged.content.unwrap().len(), 2);
        let unsynced = InstanceManifest { packs: None, ..version };
        assert_eq!(merge(&unsynced, &unsynced, &unsynced, true).content.unwrap().len(), 3);
    }

    #[test]
    fn moments_as_folder_names() {
        assert_eq!(stamp(0), "1970-01-01 00.00.00");
        assert_eq!(stamp(951_782_399_000), "2000-02-28 23.59.59");
        assert_eq!(stamp(951_782_400_000), "2000-02-29 00.00.00");
        assert_eq!(stamp(1_798_036_205_123), "2026-12-23 14.30.05");
    }
}
