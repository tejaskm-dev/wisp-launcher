//! How much disk Wisp uses: in all, by kind, and for every instance, world and server. Files that
//! share their contents (see `share`) are counted once.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::hosting::ServerStore;
use crate::instances::{GAME_DIR, InstanceStore};
use crate::worlds;

/// Folders of things Wisp fetched or unpacked on the way to something else.
const CACHE_DIRS: [&str; 3] = ["installers", "cache", "natives"];
/// Where a server's own restore points are, beside the servers.
pub const SERVER_RESTORE_POINTS: &str = ".restore-points";

/// Bytes on disk per kind of file. Together they're the whole data folder.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUsage {
    /// Worlds, mods, screenshots and settings: everything in the instances.
    pub instances: u64,
    /// The servers hosted here, with their worlds and what they run on.
    pub servers: u64,
    /// Game versions and libraries, shared by instances.
    pub game_files: u64,
    /// Sounds, textures and languages, shared by every version.
    pub assets: u64,
    pub java: u64,
    /// The journal and its restore points of worlds, and the servers' own.
    pub restore_points: u64,
    pub cache: u64,
    /// Skins, logs, friends and settings.
    pub other: u64,
}

impl StorageUsage {
    pub fn total(&self) -> u64 {
        self.instances + self.servers + self.game_files + self.assets + self.java + self.restore_points + self.cache + self.other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemKind {
    Instance,
    World,
    Server,
}

/// One instance, world or server, and the room it takes.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageItem {
    pub kind: ItemKind,
    /// The instance's or server's id; a world's folder in saves/.
    pub id: String,
    pub name: String,
    /// The instance a world is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    pub size: u64,
    /// How much of that something else on this computer uses too: deleting this one doesn't free it.
    pub shared: u64,
    /// Of the size: its worlds, and its mods and packs.
    pub worlds: u64,
    pub mods: u64,
    /// Unix milliseconds.
    pub last_used: Option<i64>,
}

/// What Settings shows: the kinds, and everything big enough to matter, biggest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageReport {
    pub usage: StorageUsage,
    pub items: Vec<StorageItem>,
}

/// The files in a folder by their contents.
#[derive(Debug, Default)]
struct Contents {
    /// Files nothing else can share.
    alone: u64,
    /// The rest, each contents once.
    marked: HashMap<(u64, u64), u64>,
}

impl Contents {
    fn of(folder: &Path) -> Self {
        let mut contents = Self::default();
        contents.add_folder(folder);
        contents
    }

    fn add_folder(&mut self, folder: &Path) {
        for_each_file(folder, |path, meta| self.add_file(path, meta));
    }

    fn add_file(&mut self, path: &Path, meta: &std::fs::Metadata) {
        match crate::disk::contents_id(path, meta) {
            Some(id) => {
                self.marked.insert(id, meta.len());
            }
            None => self.alone += meta.len(),
        }
    }

    fn add_path(&mut self, path: &Path) {
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.is_dir() => self.add_folder(path),
            Ok(meta) if meta.is_file() => self.add_file(path, &meta),
            _ => {}
        }
    }

    fn join(&mut self, other: &Contents) {
        self.alone += other.alone;
        self.marked.extend(&other.marked);
    }

    fn size(&self) -> u64 {
        self.alone + self.marked.values().sum::<u64>()
    }
}

/// Every file under a folder, without following symlinks.
pub(crate) fn for_each_file(folder: &Path, mut each: impl FnMut(&Path, &std::fs::Metadata)) {
    let mut pending: Vec<PathBuf> = vec![folder.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            // A DirEntry's metadata describes a symlink itself, not what it points to.
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file() {
                each(&entry.path(), &meta);
            }
        }
    }
}

/// The size of everything in a folder, without following symlinks.
pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    for_each_file(path, |_, meta| total += meta.len());
    total
}

/// An instance or server being measured: all of it, and the parts worth telling apart.
struct Measured {
    item: StorageItem,
    all: Contents,
}

fn children(dir: &Path) -> Vec<(String, PathBuf)> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path())).collect()
}

/// Mods, packs and what loaders make of them.
fn is_mods(name: &str) -> bool {
    matches!(name, "mods" | "resourcepacks" | "shaderpacks" | "plugins" | ".fabric" | ".quilt")
}

fn measure_instances(store: &InstanceStore) -> (Vec<Measured>, Vec<StorageItem>) {
    let mut measured = Vec::new();
    let mut found_worlds = Vec::new();
    for instance in store.list() {
        let (Some(dir), Some(game_dir)) = (store.dir_of(&instance.id), store.game_dir(&instance.id)) else { continue };
        let (mut all, mut mods, mut saves) = (Contents::default(), Contents::default(), Contents::default());
        for (name, path) in children(&dir) {
            if name != GAME_DIR {
                all.add_path(&path);
            }
        }
        for (name, path) in children(&game_dir) {
            if is_mods(&name) {
                mods.add_path(&path);
            } else if name == worlds::SAVES {
                for (folder, path) in children(&path) {
                    let world = {
                        let mut contents = Contents::default();
                        contents.add_path(&path);
                        contents
                    };
                    if let Some(info) = worlds::read_info(&path) {
                        let size = world.size();
                        found_worlds.push(StorageItem { kind: ItemKind::World, id: folder, name: info.name, instance_id: Some(instance.id.clone()), size, shared: 0, worlds: size, mods: 0, last_used: info.last_played });
                    }
                    saves.join(&world);
                }
            } else {
                all.add_path(&path);
            }
        }
        all.join(&mods);
        all.join(&saves);
        let item = StorageItem { kind: ItemKind::Instance, id: instance.id, name: instance.name, instance_id: None, size: all.size(), shared: 0, worlds: saves.size(), mods: mods.size(), last_used: instance.last_played };
        measured.push(Measured { item, all });
    }
    (measured, found_worlds)
}

fn measure_servers(store: &ServerStore) -> Vec<Measured> {
    let mut measured = Vec::new();
    for server in store.list() {
        let Some(dir) = store.dir_of(&server.id) else { continue };
        let (mut all, mut mods, mut saves) = (Contents::default(), Contents::default(), Contents::default());
        for (name, path) in children(&dir) {
            if is_mods(&name) {
                mods.add_path(&path);
            } else if path.join("level.dat").is_file() || path.join("DIM-1").is_dir() || path.join("DIM1").is_dir() {
                saves.add_path(&path);
            } else {
                all.add_path(&path);
            }
        }
        all.join(&mods);
        all.join(&saves);
        let item = StorageItem { kind: ItemKind::Server, id: server.id, name: server.name, instance_id: None, size: all.size(), shared: 0, worlds: saves.size(), mods: mods.size(), last_used: server.last_started };
        measured.push(Measured { item, all });
    }
    measured
}

/// Measures the whole data folder in one walk.
pub fn report(data_dir: &Path) -> StorageReport {
    let store = InstanceStore::new(data_dir.join("instances"));
    let servers = ServerStore::new(data_dir.join("servers"));
    // The game's files are looked at first: what an instance or server shares with them is theirs.
    let mut seen: HashSet<(u64, u64)> = HashSet::new();
    let mut grown = |contents: Contents| contents.alone + contents.marked.into_iter().filter(|(id, _)| seen.insert(*id)).map(|(_, size)| size).sum::<u64>();
    let mut usage = StorageUsage::default();
    let mut game = Contents::of(&data_dir.join("versions"));
    game.add_folder(&data_dir.join("libraries"));
    let mut owners: HashMap<(u64, u64), u32> = game.marked.keys().map(|id| (*id, 1)).collect();
    usage.game_files = grown(game);
    usage.assets = grown(Contents::of(&data_dir.join("assets")));
    usage.java = grown(Contents::of(&data_dir.join("runtimes")));
    usage.instances = grown(Contents::of(&data_dir.join("instances")));
    for (name, path) in children(&data_dir.join("servers")) {
        let mut contents = Contents::default();
        contents.add_path(&path);
        let size = grown(contents);
        if name == SERVER_RESTORE_POINTS {
            usage.restore_points += size;
        } else {
            usage.servers += size;
        }
    }
    for (name, path) in children(data_dir) {
        let kind = match name.as_str() {
            "versions" | "libraries" | "assets" | "runtimes" | "instances" | "servers" => continue,
            "journal" => &mut usage.restore_points,
            name if CACHE_DIRS.contains(&name) => &mut usage.cache,
            _ => &mut usage.other,
        };
        let mut contents = Contents::default();
        contents.add_path(&path);
        *kind += grown(contents);
    }

    let (mut measured, mut items) = measure_instances(&store);
    measured.extend(measure_servers(&servers));
    for id in measured.iter().flat_map(|one| one.all.marked.keys()) {
        *owners.entry(*id).or_default() += 1;
    }
    for mut one in measured {
        one.item.shared = one.all.marked.iter().filter(|(id, _)| owners.get(id).is_some_and(|count| *count > 1)).map(|(_, size)| size).sum();
        items.push(one.item);
    }
    items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    StorageReport { usage, items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instances::{Loader, NewInstance};

    fn put(path: PathBuf, size: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![7u8; size]).unwrap();
    }

    #[test]
    fn counts_everything_once_servers_too() {
        let root = std::env::temp_dir().join(format!("wisp-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = InstanceStore::new(root.join("instances"));
        let instance = store.create(NewInstance { name: "Big".into(), game_version: "26.3".into(), loader: Loader::Fabric, loader_version: Some("0.20.1".into()), icon: None }, Some("0.20.1".into()), 1).unwrap();
        let game = store.game_dir(&instance.id).unwrap();
        put(game.join("mods/a.jar"), 70_000);
        put(game.join("saves/Home/region/r.0.0.mca"), 20_000);
        put(game.join("saves/Home/level.dat"), 10);
        put(root.join("servers/survival/world/region/r.0.0.mca"), 5_000);
        put(root.join("servers/survival/world/level.dat"), 10);
        put(root.join("servers/paper/paper.jar"), 900);
        put(root.join("servers/.restore-points/objects/ab"), 40);
        put(root.join("journal/journal.jsonl"), 60);
        put(root.join("installers/forge.jar"), 300);
        put(root.join("skins/one.png"), 25);
        put(root.join("versions/26.3/26.3.jar"), 8_000);
        // The server runs one of the instance's mods and the game's jar, which take no more room.
        std::fs::create_dir_all(root.join("servers/survival/mods")).unwrap();
        std::fs::hard_link(game.join("mods/a.jar"), root.join("servers/survival/mods/a.jar")).unwrap();
        std::fs::hard_link(root.join("versions/26.3/26.3.jar"), root.join("servers/survival/server.jar")).unwrap();
        put(root.join("servers/survival/wisp-server.json"), 0);
        std::fs::write(
            root.join("servers/survival/wisp-server.json"),
            r#"{"id":"survival","name":"Survival","gameVersion":"26.3","loader":"fabric","loaderVersion":"0.20.1","created":1,"lastStarted":5}"#,
        )
        .unwrap();

        let report = report(&root);
        let record = std::fs::metadata(root.join("servers/survival/wisp-server.json")).unwrap().len();
        assert_eq!(report.usage.servers, 5_010 + 900 + record);
        assert_eq!((report.usage.restore_points, report.usage.cache, report.usage.other, report.usage.game_files), (100, 300, 25, 8_000));
        assert!(report.usage.instances >= 90_010 && report.usage.instances < 92_000);
        assert_eq!(report.usage.total(), dir_size(&root) - 78_000);

        let kinds: Vec<_> = report.items.iter().map(|item| (item.kind, item.name.as_str())).collect();
        assert_eq!(kinds, [(ItemKind::Instance, "Big"), (ItemKind::Server, "Survival"), (ItemKind::World, "Home")]);
        let (big, server) = (&report.items[0], &report.items[1]);
        assert_eq!((big.mods, big.worlds, big.shared), (70_000, 20_010, 70_000));
        assert_eq!((server.mods, server.worlds, server.shared, server.last_used), (70_000, 5_010, 78_000, Some(5)));
        std::fs::remove_dir_all(root).unwrap();
    }
}
