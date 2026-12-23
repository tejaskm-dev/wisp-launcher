//! Freeing room without losing anything: what no instance or server here needs and Wisp can get
//! again by itself (game versions, their sounds, Java, installers), and files stored more than
//! once, which become one (see `share`). Worlds, screenshots, settings, restore points and
//! anything the player put in by hand are never looked at.
//!
//! What's in use is worked out from what the instances and servers say they run. Where that can't
//! be told for sure (a version never started here, an installer that's gone), the files stay.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::disk::{self, contents_id};
use crate::hosting::ServerStore;
use crate::instances::{GAME_DIR, InstanceStore, Loader};
use crate::inventory::sha1_of;
use crate::launch::{self, GameFiles, VersionJson};
use crate::share::INSTANCE_FOLDERS;
use crate::storage::for_each_file;

/// Held (for reading) while shared game files are being fetched or put to use, and (for writing)
/// while unused ones are deleted, so a version is never deleted as it's being installed.
static FILES: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

/// Keeps a cleanup from starting while this is held; waits for one that's running.
pub async fn hold_files() -> tokio::sync::RwLockReadGuard<'static, ()> {
    FILES.read().await
}

/// Smaller repeats aren't worth a look.
const WORTH_SHARING: u64 = 8 * 1024;
/// Thumbnails nobody has looked at for this long are made again when somebody does.
const STALE_THUMB: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// SHA-1s of files that have a double somewhere, so they're read once.
const HASHES: &str = "cache/hashes.json";

/// What can go, by kind, in bytes.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// Installers, modpack files, unpacked libraries and server software nothing here runs.
    pub downloads: u64,
    /// Game versions no instance or server uses, with their libraries.
    pub versions: u64,
    pub version_names: Vec<String>,
    /// Sounds and textures only those versions have.
    pub sounds: u64,
    pub java: u64,
    /// Major versions: 8, 17…
    pub java_names: Vec<u32>,
    /// The same mods and libraries stored again.
    pub repeated: u64,
    pub repeated_files: u64,
    pub total: u64,
}

/// One set of contents and every place that has its own copy of it.
#[derive(Debug, Clone)]
struct Repeat {
    size: u64,
    /// By contents: the first keeps its file, the others' names are pointed at it.
    copies: Vec<Vec<PathBuf>>,
}

#[derive(Debug, Default)]
struct Found {
    plan: Plan,
    downloads: Vec<PathBuf>,
    versions: Vec<PathBuf>,
    sounds: Vec<PathBuf>,
    java: Vec<PathBuf>,
    repeats: Vec<Repeat>,
}

#[derive(Debug, thiserror::Error)]
pub enum CleanupError {
    #[error("Something is being installed or started. Try again when it's done.")]
    Busy,
    #[error("Couldn't free anything: {0}")]
    Io(#[from] std::io::Error),
}

// ── What's needed ──

#[derive(Debug, Default)]
struct Needs {
    /// Minecraft versions.
    games: BTreeSet<String>,
    /// Folders in versions/ that loaders made.
    profiles: BTreeSet<String>,
    installers: BTreeSet<String>,
    java: BTreeSet<u32>,
    /// Forge or NeoForge runs here: its installer makes files no list names.
    forge: bool,
    /// One of those whose folder can't be told: every folder of theirs stays.
    unsure: bool,
    /// "paper-1.21.4-" and so on: server software in use.
    software: BTreeSet<String>,
}

impl Needs {
    fn of(data_dir: &Path) -> Self {
        let mut needs = Self::default();
        for instance in InstanceStore::new(data_dir.join("instances")).list() {
            needs.add(data_dir, &instance.game_version, instance.loader, instance.loader_version.as_deref(), instance.java_major);
        }
        for server in ServerStore::new(data_dir.join("servers")).list() {
            needs.add(data_dir, &server.game_version, server.loader, server.loader_version.as_deref(), server.java_major);
            if let Some(software) = server.software {
                needs.software.insert(format!("{}-{}", software.as_str(), server.game_version));
            }
        }
        needs
    }

    fn add(&mut self, data_dir: &Path, game: &str, loader: Loader, loader_version: Option<&str>, java_major: Option<u32>) {
        self.games.insert(game.to_string());
        self.java.extend(java_major);
        let Some(loader_version) = loader_version else { return };
        match loader {
            Loader::Vanilla => {}
            Loader::Fabric => drop(self.profiles.insert(format!("fabric-loader-{loader_version}-{game}"))),
            Loader::Quilt => drop(self.profiles.insert(format!("quilt-loader-{loader_version}-{game}"))),
            Loader::Forge | Loader::NeoForge => {
                self.forge = true;
                let installer = launch::installer::installer_url(loader, game, loader_version).and_then(|url| url.rsplit('/').next().map(String::from));
                let profile = installer.as_ref().and_then(|name| launch::installer::profile_version_id(&data_dir.join("installers").join(name)).ok());
                self.installers.extend(installer);
                match profile {
                    Some(id) => drop(self.profiles.insert(id)),
                    None => self.unsure = true,
                }
            }
        }
    }

    /// Whether a folder in versions/ or natives/ is needed.
    fn version(&self, id: &str) -> bool {
        self.games.contains(id) || self.profiles.contains(id) || (self.unsure && id.contains("forge"))
    }
}

// ── Finding what isn't ──

fn entries(dir: &Path) -> Vec<(String, PathBuf)> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path())).collect()
}

/// "fabric-loader-0.20.1-1.18.2" as people say it.
fn version_name(id: &str) -> String {
    for (prefix, name) in [("fabric-loader-", "Fabric"), ("quilt-loader-", "Quilt")] {
        if let Some((_, game)) = id.strip_prefix(prefix).and_then(|rest| rest.split_once('-')) {
            return format!("{name} {game}");
        }
    }
    match id.split_once('-') {
        Some(("neoforge", version)) => format!("NeoForge {version}"),
        Some((game, rest)) if rest.starts_with("forge-") => format!("Forge {game}"),
        _ => id.to_string(),
    }
}

fn unused(data_dir: &Path) -> Found {
    let needs = Needs::of(data_dir);
    let files = GameFiles::new(data_dir);
    let mut found = Found::default();

    // Versions, and the libraries only they use.
    let (mut kept, mut gone): (HashSet<PathBuf>, HashSet<PathBuf>) = Default::default();
    let mut used_versions: BTreeMap<String, Option<VersionJson>> = needs.games.iter().map(|id| (id.clone(), None)).collect();
    for (id, path) in entries(&data_dir.join("versions")) {
        if !path.is_dir() {
            continue;
        }
        let json: Option<VersionJson> = std::fs::read(path.join(format!("{id}.json"))).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let libraries = json.as_ref().map(|json| launch::library_files(&files, json)).unwrap_or_default();
        if needs.version(&id) {
            kept.extend(libraries);
            if needs.games.contains(&id) {
                used_versions.insert(id, json);
            }
        } else {
            gone.extend(libraries);
            found.plan.version_names.push(version_name(&id));
            found.versions.push(path);
        }
    }
    let libraries = data_dir.join("libraries");
    if needs.forge {
        found.versions.extend(gone.difference(&kept).filter(|path| path.is_file()).cloned());
    } else {
        // Nothing here makes libraries of its own, so whatever no version lists is left over.
        for_each_file(&libraries, |path, _| {
            if !kept.contains(path) {
                found.versions.push(path.to_path_buf());
            }
        });
    }
    found.plan.version_names.sort_by(|a, b| version_order(b).cmp(&version_order(a)).then_with(|| a.cmp(b)));
    found.plan.version_names.dedup();

    // Sounds: everything the versions in use don't name.
    let assets = data_dir.join("assets");
    let mut indexes = BTreeSet::new();
    let mut objects: HashSet<String> = HashSet::new();
    let mut sure = true;
    for json in used_versions.values().flatten() {
        let Some(index) = &json.asset_index else { continue };
        if indexes.insert(index.id.clone()) {
            match launch::asset_hashes(&files, &index.id) {
                Some(hashes) => objects.extend(hashes),
                // Not fetched yet: that version was never started here, and downloads what it
                // needs. There but damaged: what it has can't be told from what's left over.
                None => sure &= !assets.join("indexes").join(format!("{}.json", index.id)).exists(),
            }
        }
    }
    if sure {
        for (_, folder) in entries(&assets.join("objects")) {
            found.sounds.extend(entries(&folder).into_iter().filter(|(hash, _)| !objects.contains(hash)).map(|(_, path)| path));
        }
        found.sounds.extend(entries(&assets.join("indexes")).into_iter().filter(|(name, _)| !indexes.contains(name.trim_end_matches(".json"))).map(|(_, path)| path));
        found.sounds.extend(entries(&assets.join("virtual")).into_iter().filter(|(id, _)| !indexes.contains(id)).map(|(_, path)| path));
    }

    // Java: which one a version runs on is in its file, so a version without one keeps them all.
    if used_versions.values().all(Option::is_some) {
        let mut components: BTreeSet<String> = needs.java.iter().filter_map(|major| launch::java::component_for(*major)).map(String::from).collect();
        for json in used_versions.values().flatten() {
            let component = json.java_version.as_ref().map_or("jre-legacy", |java| java.component.as_str());
            components.insert(component.to_string());
            components.insert(launch::macos::apple_silicon_java(component).to_string());
        }
        for (component, path) in entries(&data_dir.join("runtimes")) {
            if path.is_dir() && !components.contains(&component) {
                found.plan.java_names.extend(launch::major_version(&component));
                found.java.push(path);
            }
        }
        found.plan.java_names.sort_unstable();
    }

    // Downloads that did their job.
    found.downloads.extend(entries(&data_dir.join("installers")).into_iter().filter(|(name, _)| !needs.installers.contains(name)).map(|(_, path)| path));
    found.downloads.extend(entries(&data_dir.join("natives")).into_iter().filter(|(id, _)| !needs.version(id.strip_suffix(crate::fence::NATIVES).unwrap_or(id))).map(|(_, path)| path));
    found.downloads.extend(entries(&data_dir.join("cache/modpacks")).into_iter().map(|(_, path)| path));
    for_each_file(&data_dir.join("cache/thumbs"), |path, meta| {
        let stale = |time: std::io::Result<SystemTime>| time.ok().and_then(|time| time.elapsed().ok()).is_some_and(|age| age > STALE_THUMB);
        if stale(meta.modified()) && stale(meta.accessed()) {
            found.downloads.push(path.to_path_buf());
        }
    });
    for software in ["paper", "purpur", "folia", "spigot"] {
        let folder = data_dir.join("servers").join(software);
        // (A server can have the name too: its record tells.)
        if folder.join(crate::hosting::RECORD).exists() {
            continue;
        }
        for (name, path) in entries(&folder) {
            let used = needs.software.iter().any(|wanted| name.strip_prefix(wanted.as_str()).is_some_and(|rest| rest.starts_with(['-', '.'])));
            if path.is_file() && name.starts_with(&format!("{software}-")) && !used {
                found.downloads.push(path);
            }
        }
    }
    found
}

/// Newest first, whatever the loader: "Fabric 1.21.4" sorts as 1.21.4.
fn version_order(name: &str) -> Vec<u32> {
    name.rsplit(' ').next().unwrap_or(name).split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

/// How much room deleting these gives back. Contents that some other file still holds don't.
pub(crate) fn freed_by(paths: &[PathBuf]) -> u64 {
    let mut alone = 0;
    // By contents, then by file: its size, how many names it has, and how many of those go.
    let mut marked: HashMap<(u64, u64), (u64, HashMap<PathKey, (u64, u64)>)> = HashMap::new();
    let mut add = |path: &Path, meta: &std::fs::Metadata| match contents_id(path, meta) {
        None => alone += meta.len(),
        Some(id) => {
            let (_, names) = marked.entry(id).or_insert_with(|| (meta.len(), HashMap::new()));
            let (_, going) = names.entry(path_key(path, meta)).or_insert_with(|| (disk::names(path), 0));
            *going += 1;
        }
    };
    for path in paths {
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.is_dir() => for_each_file(path, &mut add),
            Ok(meta) if meta.is_file() => add(path, &meta),
            _ => {}
        }
    }
    alone + marked.values().filter(|(_, names)| names.values().all(|(all, going)| going >= all)).map(|(size, _)| size).sum::<u64>()
}

/// One file, whatever name it's reached by. (Where that can't be asked, its contents tell.)
type PathKey = u64;
fn path_key(_path: &Path, _meta: &std::fs::Metadata) -> PathKey {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        _meta.ino()
    }
    #[cfg(not(unix))]
    {
        0
    }
}

// ── Repeats ──

/// SHA-1s by path, good while the file's size and time are what they were.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Hashes(HashMap<PathBuf, (u64, u128, String)>);

fn modified(meta: &std::fs::Metadata) -> u128 {
    meta.modified().ok().and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |since| since.as_nanos())
}

/// Files that are only ever replaced whole, in every instance and server but the ones in use.
fn shareable_files(data_dir: &Path, in_use: &HashSet<String>) -> Vec<(PathBuf, std::fs::Metadata)> {
    let mut found = Vec::new();
    let is_jar = |path: &Path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("jar"));
    for (id, dir) in entries(&data_dir.join("instances")) {
        if in_use.contains(&id) {
            continue;
        }
        for folder in INSTANCE_FOLDERS {
            for (name, path) in entries(&dir.join(GAME_DIR).join(folder)) {
                let whole = [".jar", ".zip", ".jar.disabled", ".zip.disabled"].iter().any(|ending| name.to_ascii_lowercase().ends_with(ending));
                if whole && let Ok(meta) = std::fs::symlink_metadata(&path) {
                    found.push((path, meta));
                }
            }
        }
    }
    for (id, dir) in entries(&data_dir.join("servers")) {
        if in_use.contains(&id) || !dir.join(crate::hosting::RECORD).is_file() {
            continue;
        }
        for folder in ["mods", "libraries", "versions"] {
            for_each_file(&dir.join(folder), |path, meta| {
                if is_jar(path) {
                    found.push((path.to_path_buf(), meta.clone()));
                }
            });
        }
    }
    // The game's own libraries are fetched whole too; the ones servers have again are the same.
    for_each_file(&data_dir.join("libraries"), |path, meta| {
        if is_jar(path) {
            found.push((path.to_path_buf(), meta.clone()));
        }
    });
    found.retain(|(_, meta)| meta.is_file() && meta.len() >= WORTH_SHARING);
    found
}

fn repeats(data_dir: &Path, in_use: &HashSet<String>) -> Vec<Repeat> {
    // By size, then by contents: only files as long as another one have to be read.
    let mut by_size: HashMap<u64, HashMap<(u64, u64), Vec<(PathBuf, u128)>>> = HashMap::new();
    for (number, (path, meta)) in shareable_files(data_dir, in_use).into_iter().enumerate() {
        // (Where a lone file has no id, a number no drive uses stands in.)
        let id = contents_id(&path, &meta).unwrap_or((u64::MAX, number as u64));
        by_size.entry(meta.len()).or_default().entry(id).or_default().push((path, modified(&meta)));
    }
    by_size.retain(|_, contents| contents.len() > 1);

    let cache = data_dir.join(HASHES);
    let known: Hashes = std::fs::read(&cache).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let wanted: Vec<(u64, Vec<(PathBuf, u128)>)> = by_size.into_iter().flat_map(|(size, contents)| contents.into_values().map(move |paths| (size, paths))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let hashed = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some((size, paths)) = wanted.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let Some((path, time)) = paths.first() else { continue };
                    let sha1 = known.0.get(path).filter(|(old_size, old_time, _)| old_size == size && old_time == time).map(|(_, _, sha1)| sha1.clone()).or_else(|| sha1_of(path));
                    if let Some(sha1) = sha1 {
                        hashed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((*size, sha1, paths));
                    }
                }
            });
        }
    });
    let hashed = hashed.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner());
    let now_known = Hashes(hashed.iter().filter_map(|(size, sha1, paths)| paths.first().map(|(path, time)| (path.clone(), (*size, *time, sha1.clone())))).collect());
    if let Ok(bytes) = serde_json::to_vec(&now_known) {
        let _ = disk::write(&cache, &bytes);
    }

    let mut groups: HashMap<(u64, String), Vec<Vec<PathBuf>>> = HashMap::new();
    for (size, sha1, paths) in hashed {
        groups.entry((size, sha1)).or_default().push(paths.iter().map(|(path, _)| path.clone()).collect());
    }
    groups
        .into_iter()
        .filter(|(_, copies)| copies.len() > 1)
        .map(|((size, _), mut copies)| {
            // The one with the most names stays, so the fewest are changed.
            copies.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
            Repeat { size, copies }
        })
        .collect()
}

impl Repeat {
    /// The names that need pointing at the first copy, for the ones that give room back: a file
    /// something outside these folders holds too would stay.
    fn doubles(&self) -> impl Iterator<Item = &Vec<PathBuf>> {
        self.copies.iter().skip(1).filter(|paths| paths.first().is_some_and(|path| disk::names(path) <= paths.len() as u64))
    }

    /// Makes the copies one. Returns how much room that gave back.
    fn settle(&self) -> u64 {
        let Some(keep) = self.copies.first().and_then(|paths| paths.first()) else { return 0 };
        let Ok(before) = std::fs::metadata(keep) else { return 0 };
        let mut freed = 0;
        for paths in self.doubles() {
            let linked = paths.iter().filter(|path| {
                // Changed since it was read: it isn't a repeat any more.
                let same = std::fs::metadata(path).is_ok_and(|meta| meta.len() == before.len());
                same && disk::link_over(keep, path).is_ok()
            });
            if linked.count() == paths.len() {
                freed += self.size;
            }
        }
        freed
    }
}

// ── Together ──

fn find(data_dir: &Path, in_use: &HashSet<String>) -> Found {
    let mut found = unused(data_dir);
    // Libraries about to go aren't shared first.
    let going: HashSet<&PathBuf> = found.versions.iter().collect();
    found.repeats = repeats(data_dir, in_use)
        .into_iter()
        .filter_map(|mut repeat| {
            for paths in &mut repeat.copies {
                paths.retain(|path| !going.contains(path));
            }
            repeat.copies.retain(|paths| !paths.is_empty());
            (repeat.copies.len() > 1).then_some(repeat)
        })
        .collect();
    let plan = &mut found.plan;
    plan.downloads = freed_by(&found.downloads);
    plan.versions = freed_by(&found.versions);
    plan.sounds = freed_by(&found.sounds);
    plan.java = freed_by(&found.java);
    for repeat in &found.repeats {
        let doubles = repeat.doubles().count() as u64;
        plan.repeated += repeat.size * doubles;
        plan.repeated_files += doubles;
    }
    plan.total = plan.downloads + plan.versions + plan.sounds + plan.java + plan.repeated;
    found
}

/// What could go right now. `in_use` names the instances and servers that are running.
pub fn plan(data_dir: &Path, in_use: &HashSet<String>) -> Plan {
    find(data_dir, in_use).plan
}

fn delete(paths: &[PathBuf], freed: &mut u64, trouble: &mut Option<std::io::Error>) {
    let size = freed_by(paths);
    let mut left = Vec::new();
    for path in paths {
        let gone = match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
            Ok(_) => std::fs::remove_file(path),
            Err(error) => Err(error),
        };
        match gone {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                left.push(path.clone());
                trouble.get_or_insert(error);
            }
            _ => {
                // Folders that held nothing else (a library's own, one per version).
                let mut parent = path.parent();
                while let Some(dir) = parent.filter(|dir| dir.components().count() > 1 && std::fs::remove_dir(dir).is_ok()) {
                    parent = dir.parent();
                }
            }
        }
    }
    *freed += size.saturating_sub(freed_by(&left));
}

/// Frees what `plan` shows, worked out again: an instance may have been made since. Returns the
/// bytes freed.
pub fn run(data_dir: &Path, in_use: &HashSet<String>) -> Result<u64, CleanupError> {
    let _alone = FILES.try_write().map_err(|_| CleanupError::Busy)?;
    let found = find(data_dir, in_use);
    let (mut freed, mut trouble) = (0, None);
    for paths in [&found.downloads, &found.versions, &found.sounds, &found.java] {
        delete(paths, &mut freed, &mut trouble);
    }
    freed += found.repeats.iter().map(Repeat::settle).sum::<u64>();
    match trouble {
        Some(error) if freed == 0 => Err(error.into()),
        _ => Ok(freed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instances::NewInstance;

    fn put(path: PathBuf, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn data(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("wisp-cleanup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn make(root: &Path, name: &str, game: &str, loader: Loader, version: Option<&str>) -> PathBuf {
        let store = InstanceStore::new(root.join("instances"));
        let version = version.map(String::from);
        let made = store.create(NewInstance { name: name.into(), game_version: game.into(), loader, loader_version: version.clone(), icon: None }, version, 1).unwrap();
        store.game_dir(&made.id).unwrap()
    }

    /// A version as a launch leaves it: its file, jar, one library of its own, one every version
    /// has, and two sounds, one of them everyone's.
    fn version(root: &Path, id: &str, java: &str, own: char) {
        let hash = |c: char| c.to_string().repeat(40);
        let library = |name: &str| format!(r#"{{"name":"{name}","downloads":{{"artifact":{{"path":"{path}","url":"https://x/{path}","size":100,"sha1":"{}"}}}}}}"#, hash('0'), path = format!("{}.jar", name.replace(':', "/")));
        let json = format!(
            r#"{{"id":"{id}","assetIndex":{{"id":"{own}","sha1":"","size":1,"url":""}},"javaVersion":{{"component":"{java}","majorVersion":1}},"libraries":[{},{}]}}"#,
            library("all:shared:1"),
            library(&format!("only:{own}:1"))
        );
        put(root.join(format!("versions/{id}/{id}.json")), json.as_bytes());
        put(root.join(format!("versions/{id}/{id}.jar")), &[own as u8; 5000]);
        put(root.join("libraries/all/shared/1.jar"), &[1; 100]);
        put(root.join(format!("libraries/only/{own}/1.jar")), &[2; 100]);
        put(root.join(format!("assets/indexes/{own}.json")), format!(r#"{{"objects":{{"a":{{"hash":"{}","size":10}},"b":{{"hash":"{}","size":20}}}}}}"#, hash('f'), hash(own)).as_bytes());
        put(root.join(format!("assets/objects/ff/{}", hash('f'))), &[3; 10]);
        put(root.join(format!("assets/objects/{own}{own}/{}", hash(own))), &[own as u8; 20]);
        put(root.join(format!("runtimes/{java}/mac/bin")), &[4; 1000]);
    }

    #[test]
    fn frees_what_nothing_uses_and_nothing_else() {
        let root = data("unused");
        make(&root, "Now", "26.3", Loader::Fabric, Some("0.20.1"));
        version(&root, "26.3", "java-runtime-epsilon", 'a');
        version(&root, "1.16.5", "jre-legacy", 'b');
        put(root.join("versions/fabric-loader-0.20.1-26.3/fabric-loader-0.20.1-26.3.json"), br#"{"id":"x","libraries":[{"name":"net:loader:1","url":"https://y/"}]}"#);
        put(root.join("libraries/net/loader/1/loader-1.jar"), &[5; 50]);
        put(root.join("versions/fabric-loader-0.18.4-26.3/fabric-loader-0.18.4-26.3.json"), br#"{"id":"y","libraries":[]}"#);
        put(root.join("installers/forge-1.16.5-1-installer.jar"), &[6; 700]);
        put(root.join("natives/1.16.5/lib.dylib"), &[6; 30]);
        put(root.join("natives/26.3/lib.dylib"), &[6; 40]);
        put(root.join("cache/modpacks/abc.mrpack"), &[6; 7]);
        put(root.join("cache/thumbs/new.jpg"), &[6; 9]);
        put(root.join("servers/paper/paper-1.21.4-232.jar"), &[6; 800]);
        put(root.join("journal/journal.jsonl"), b"kept");
        let world = root.join("instances/now/minecraft/saves/Home/level.dat");
        put(world.clone(), b"a world");

        let plan = plan(&root, &HashSet::new());
        assert_eq!(plan.version_names, ["Fabric 26.3", "1.16.5"]);
        assert_eq!((plan.downloads, plan.java, plan.java_names.as_slice()), (700 + 30 + 7 + 800, 1000, [8].as_slice()));
        assert!(plan.versions > 5000 && plan.versions < 6500 && plan.sounds > 20, "{plan:?}");
        assert_eq!(plan.total, plan.downloads + plan.versions + plan.sounds + plan.java);

        assert_eq!(run(&root, &HashSet::new()).unwrap(), plan.total);
        for kept in [
            "versions/26.3/26.3.jar",
            "versions/fabric-loader-0.20.1-26.3/fabric-loader-0.20.1-26.3.json",
            "libraries/all/shared/1.jar",
            "libraries/only/a/1.jar",
            "libraries/net/loader/1/loader-1.jar",
            "natives/26.3/lib.dylib",
            "cache/thumbs/new.jpg",
            "runtimes/java-runtime-epsilon/mac/bin",
            "journal/journal.jsonl",
        ] {
            assert!(root.join(kept).exists(), "{kept} went");
        }
        assert!(root.join(format!("assets/objects/ff/{}", "f".repeat(40))).exists() && root.join("assets/indexes/a.json").exists());
        for gone in ["versions/1.16.5", "versions/fabric-loader-0.18.4-26.3", "libraries/only/b", "assets/objects/bb", "assets/indexes/b.json", "runtimes/jre-legacy", "servers/paper", "natives/1.16.5"] {
            assert!(!root.join(gone).exists(), "{gone} stayed");
        }
        assert_eq!(std::fs::read(world).unwrap(), b"a world");
        assert_eq!(super::plan(&root, &HashSet::new()).total, 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn keeps_what_it_cannot_be_sure_about() {
        let root = data("unsure");
        // Never started here: which Java and sounds it needs isn't known yet. And a Forge whose
        // installer is gone, so its folder can't be named.
        make(&root, "New", "26.4", Loader::Vanilla, None);
        make(&root, "Forged", "26.3", Loader::NeoForge, Some("26.3.0.113"));
        version(&root, "26.3", "java-runtime-epsilon", 'a');
        put(root.join("versions/neoforge-26.3.0.113/neoforge-26.3.0.113.json"), br#"{"id":"n","libraries":[]}"#);
        put(root.join("libraries/net/neoforged/made-by-installer.jar"), &[1; 50]);
        put(root.join("runtimes/jre-legacy/mac/bin"), &[1; 50]);
        let plan = plan(&root, &HashSet::new());
        assert_eq!((plan.total, plan.version_names.len()), (0, 0), "{plan:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stores_repeats_once_and_leaves_games_in_use_alone() {
        let root = data("repeats");
        let (one, two, three) = (make(&root, "One", "26.3", Loader::Fabric, None), make(&root, "Two", "26.3", Loader::Fabric, None), make(&root, "Three", "26.3", Loader::Fabric, None));
        let sodium = vec![9u8; 40_000];
        for (dir, name) in [(&one, "sodium.jar"), (&two, "sodium-copy.jar"), (&three, "sodium.jar.disabled")] {
            put(dir.join("mods").join(name), &sodium);
        }
        // As long, but something else; and one of the player's own worlds, never looked at.
        put(two.join("mods/other.jar"), &vec![8u8; 40_000]);
        put(two.join("saves/Home/region.jar"), &sodium);
        put(root.join("servers/smp/wisp-server.json"), b"{}");
        put(root.join("servers/smp/mods/sodium.jar"), &sodium);

        let busy: HashSet<String> = ["three".to_string()].into();
        let first = plan(&root, &busy);
        assert_eq!((first.repeated, first.repeated_files), (80_000, 2));
        assert_eq!(run(&root, &busy).unwrap(), 80_000);
        assert!(disk::same_file(&one.join("mods/sodium.jar"), &two.join("mods/sodium-copy.jar")));
        assert!(disk::same_file(&one.join("mods/sodium.jar"), &root.join("servers/smp/mods/sodium.jar")));
        assert!(!disk::same_file(&one.join("mods/sodium.jar"), &three.join("mods/sodium.jar.disabled")));
        assert!(!disk::same_file(&one.join("mods/sodium.jar"), &two.join("saves/Home/region.jar")));
        assert_eq!(std::fs::read(two.join("mods/other.jar")).unwrap()[0], 8);
        // Closed since: the last one joins them. Then there's nothing left.
        assert_eq!(run(&root, &HashSet::new()).unwrap(), 40_000);
        assert_eq!(plan(&root, &HashSet::new()).repeated, 0);
        assert!(std::fs::read_dir(two.join("mods")).unwrap().count() == 2, "nothing was left behind");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn waits_for_nothing_while_files_are_in_use() {
        let root = data("busy");
        let held = hold_files().await;
        // Reading twice at once is fine; deleting isn't.
        let again = hold_files().await;
        assert!(matches!(run(&root, &HashSet::new()), Err(CleanupError::Busy)));
        drop((held, again));
    }
}
