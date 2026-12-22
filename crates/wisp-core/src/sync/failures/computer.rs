//! A pretend computer with its own Wisp, and helpers to play, deliver and break things.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use crate::device::DeviceInfo;
use crate::instances::{Instance, InstanceStore, Loader, NewInstance};
use crate::nbt::{Tag, to_bytes};
use crate::settings::SyncPrefs;
use crate::snapshots::{SnapshotReason, Snapshots};
use crate::sync::engine::*;
use crate::sync::state::Store;
use crate::sync::{Fetch, FetchError, SyncError, sha1_of};

pub const MINUTE: i64 = 60 * 1000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

thread_local! {
    /// Each test runs on a thread of its own, so each has its own time.
    static CLOCK: Cell<i64> = const { Cell::new(1_700_000_000_000) };
    /// How far the clock of the computer that's acting is off.
    static OFF_BY: Cell<i64> = const { Cell::new(0) };
}

pub fn tick() -> i64 {
    CLOCK.with(|clock| {
        clock.set(clock.get() + 1000);
        clock.get() + OFF_BY.get()
    })
}

pub fn later(by: i64) {
    CLOCK.with(|clock| clock.set(clock.get() + by));
}

pub fn set_clock(at: i64) {
    CLOCK.with(|clock| clock.set(at));
}

struct NoMods;

impl Fetch for NoMods {
    fn download(&self, _url: &str, _sha1: &str, _target: &Path) -> Result<(), FetchError> {
        Err(FetchError::Unreachable)
    }
    fn known(&self, _sha1s: &[String]) -> Option<HashMap<String, String>> {
        Some(HashMap::new())
    }
}

pub struct Pc {
    pub data: PathBuf,
    pub cloud: PathBuf,
    pub instances: InstanceStore,
    pub snapshots: Snapshots,
    pub prefs: SyncPrefs,
    pub device: DeviceInfo,
    pub playing: RefCell<HashSet<String>>,
    pub off_by: i64,
    pub stop: Cell<bool>,
}

impl Pc {
    pub fn new(root: &Path, name: &str, cloud: &Path) -> Self {
        let data = root.join(name);
        std::fs::create_dir_all(&data).unwrap();
        Self {
            cloud: cloud.to_path_buf(),
            instances: InstanceStore::new(data.join("instances")),
            snapshots: Snapshots::new(data.join("journal")),
            data,
            prefs: SyncPrefs::default(),
            device: DeviceInfo { name: name.into(), os: "macOS".into() },
            playing: RefCell::default(),
            off_by: 0,
            stop: Cell::new(false),
        }
    }

    pub fn with<T>(&self, act: impl FnOnce(&Context) -> T) -> T {
        self.watched(&|_| {}, act)
    }

    /// The same, told of everything that moves.
    pub fn watched<T>(&self, activity: &dyn Fn(Option<Activity>), act: impl FnOnce(&Context) -> T) -> T {
        let playing = |id: &str| self.playing.borrow().contains(id);
        let hold = |id: &str, work: &mut dyn FnMut()| {
            let free = !self.playing.borrow().contains(id);
            if free {
                work();
            }
            free
        };
        let stop = || self.stop.get();
        OFF_BY.set(self.off_by);
        let result = act(&Context {
            data: &self.data,
            instances: &self.instances,
            snapshots: &self.snapshots,
            prefs: &self.prefs,
            device: &self.device,
            fetch: &NoMods,
            activity,
            playing: &playing,
            hold: &hold,
            stop: &stop,
            keep_restore_points: 10,
            now: tick,
        });
        OFF_BY.set(0);
        result
    }

    pub fn connect(&self) -> Overview {
        self.with(|ctx| connect(ctx, &self.cloud).unwrap())
    }

    pub fn sync(&self) -> Overview {
        self.try_sync().unwrap()
    }

    pub fn try_sync(&self) -> Result<Overview, SyncError> {
        self.with(|ctx| run(ctx, Scope::Everything))
    }

    pub fn make(&self, name: &str) -> Instance {
        self.instances.create(NewInstance { name: name.into(), game_version: "1.21.1".into(), loader: Loader::Fabric, loader_version: Some("0.16.5".into()), icon: None }, Some("0.16.5".into()), tick()).unwrap()
    }

    pub fn only(&self) -> Instance {
        let list = self.instances.list();
        assert_eq!(list.len(), 1, "{list:#?}");
        list.into_iter().next().unwrap()
    }

    pub fn game(&self) -> PathBuf {
        self.instances.game_dir(&self.only().id).unwrap()
    }

    pub fn saves(&self) -> PathBuf {
        self.game().join("saves")
    }

    pub fn write(&self, path: &str, bytes: &[u8]) {
        put(&self.game().join(path), bytes);
    }

    pub fn has(&self, path: &str) -> bool {
        self.game().join(path).exists()
    }

    pub fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.game().join(path)).unwrap_or_else(|_| "<missing>".into())
    }

    /// A play session in a world: what it holds afterwards, dated by this computer's clock.
    pub fn play(&self, world: &str, seed: i64, text: &str) {
        let at = tick() + self.off_by;
        play_in(&self.saves().join(world), world, seed, text, at);
    }

    pub fn world(&self, world: &str) -> String {
        self.read(&format!("saves/{world}/region/r.0.0.mca"))
    }

    /// What every world here holds, by folder.
    pub fn worlds(&self) -> Vec<(String, String)> {
        ls(&self.saves()).into_iter().filter(|name| !name.starts_with('.')).map(|name| (name.clone(), self.world(&name))).collect()
    }

    /// Whether some restore point here that no tidying removes holds a world as `text`.
    pub fn kept(&self, text: &str) -> bool {
        let hash = sha1_of(text.as_bytes());
        self.snapshots.list().iter().filter(|point| !matches!(point.reason, SnapshotReason::Auto | SnapshotReason::Sync)).any(|point| self.snapshots.entries(&point.id).unwrap().iter().any(|entry| entry.hash == hash && self.snapshots.has_object(&entry.hash)))
    }

    pub fn start(&self) {
        self.playing.borrow_mut().insert(self.only().id);
        self.with(|ctx| check_in(ctx).unwrap());
    }

    /// The game closed: what it changed is sent.
    pub fn close(&self) -> Overview {
        let id = self.only().id;
        self.playing.borrow_mut().remove(&id);
        self.with(|ctx| run(ctx, Scope::Instance(&id)).unwrap())
    }

    pub fn state(&self) -> crate::sync::state::State {
        Store::new(&self.data).load().unwrap()
    }

    /// The key of a world in the cloud, by its folder here.
    pub fn key(&self, folder: &str) -> String {
        overview(&self.data).items.into_iter().find(|item| item.world.as_deref() == Some(folder)).unwrap_or_else(|| panic!("no {folder}")).key
    }
}

/// A level.dat as Minecraft writes it, as far as Wisp reads it.
pub fn level(name: &str, seed: i64, text: &str) -> Vec<u8> {
    let compound = |entries: Vec<(&str, Tag)>| Tag::Compound(entries.into_iter().map(|(key, tag)| (key.to_string(), tag)).collect());
    to_bytes(&compound(vec![("Data", compound(vec![("LevelName", Tag::String(name.into())), ("WorldGenSettings", compound(vec![("seed", Tag::Long(seed))])), ("Text", Tag::String(text.into()))]))]))
}

pub fn play_in(dir: &Path, name: &str, seed: i64, text: &str, at: i64) {
    for (file, bytes) in [("level.dat", level(name, seed, text)), ("region/r.0.0.mca", text.as_bytes().to_vec())] {
        put(&dir.join(file), &bytes);
        date(&dir.join(file), at);
    }
}

pub fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

pub fn date(path: &Path, at: i64) {
    std::fs::File::options().write(true).open(path).unwrap().set_modified(UNIX_EPOCH + Duration::from_millis(at as u64)).unwrap();
}

pub fn fresh(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("wisp-sync-failures-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

/// Removes a test's folder when it passed (a failed one stays, to look at).
pub fn done(root: PathBuf) {
    let _ = std::fs::remove_dir_all(root);
}

pub fn state_of<'a>(overview: &'a Overview, name: &str) -> &'a ItemState {
    &overview.items.iter().find(|item| item.name == name).unwrap_or_else(|| panic!("no {name} in {:#?}", overview.items)).state
}

/// Two computers with one folder between them, as if everything arrived at once.
pub fn pair(name: &str) -> (PathBuf, Pc, Pc) {
    let root = fresh(name);
    let cloud = root.join("OneDrive/Wisp");
    let (a, b) = (Pc::new(&root, "A", &cloud), Pc::new(&root, "B", &cloud));
    (root, a, b)
}

/// Two computers each with a copy of the folder of their own, as in life. What one writes only
/// gets to the other when it's delivered.
pub fn apart(name: &str) -> (PathBuf, Pc, Pc) {
    let root = fresh(name);
    let (a, b) = (Pc::new(&root, "A", &root.join("ca/Wisp")), Pc::new(&root, "B", &root.join("cb/Wisp")));
    std::fs::create_dir_all(&b.cloud).unwrap();
    (root, a, b)
}

pub fn ls(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

pub fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_type().unwrap().is_dir() { files.extend(files_in(&entry.path())) } else { files.push(entry.path()) }
    }
    files.sort();
    files
}

/// Copies one file as a cloud app does: whole, with its date.
pub fn carry(from: &Path, to: &Path) {
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::copy(from, to).unwrap();
    let at = std::fs::metadata(from).unwrap().modified().unwrap();
    std::fs::File::options().write(true).open(to).unwrap().set_modified(at).unwrap();
}

/// Brings `to` what it lacks of `from` (and newer device records), where `takes` says so.
pub fn deliver_some(from: &Path, to: &Path, takes: &mut dyn FnMut(&Path) -> bool) {
    for path in files_in(from) {
        let target = to.join(path.strip_prefix(from).unwrap());
        let newer = path.to_string_lossy().contains("/devices/") && target.exists() && std::fs::metadata(&path).unwrap().modified().unwrap() > std::fs::metadata(&target).unwrap().modified().unwrap();
        if (!target.exists() || newer) && takes(&path) {
            carry(&path, &target);
        }
    }
}

/// Everything gets everywhere.
pub fn meet(computers: &[&Pc]) {
    for from in computers {
        for to in computers {
            if from.cloud != to.cloud {
                deliver_some(&from.cloud, &to.cloud, &mut |_| true);
            }
        }
    }
}

pub fn object(cloud: &Path, bytes: &[u8]) -> PathBuf {
    let hash = sha1_of(bytes);
    cloud.join("objects").join(&hash[..2]).join(&hash[2..])
}

/// A copy of a folder, dates and all, in place of whatever was there.
pub fn copy_tree(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() { copy_tree(&entry.path(), &target) } else { carry(&entry.path(), &target) }
    }
}
