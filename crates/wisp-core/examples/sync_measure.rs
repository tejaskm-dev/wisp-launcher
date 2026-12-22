//! How long syncing takes and how much memory it needs, with two pretend computers and made-up
//! worlds in a temp folder: `cargo run --release --example sync_measure -- 300` (megabytes).
use std::path::{Path, PathBuf};
use std::time::Instant;

use wisp_core::device::DeviceInfo;
use wisp_core::instances::{InstanceStore, Loader, NewInstance};
use wisp_core::settings::SyncPrefs;
use wisp_core::snapshots::Snapshots;
use wisp_core::sync::{self, Activity, Context, Fetch, FetchError, Overview, Scope};

struct NoMods;

impl Fetch for NoMods {
    fn download(&self, _: &str, _: &str, _: &Path) -> Result<(), FetchError> {
        Err(FetchError::Unreachable)
    }
    fn known(&self, _: &[String]) -> Option<std::collections::HashMap<String, String>> {
        Some(Default::default())
    }
}

struct Computer {
    data: PathBuf,
    instances: InstanceStore,
    snapshots: Snapshots,
    device: DeviceInfo,
}

impl Computer {
    fn new(root: &Path, name: &str) -> Self {
        let data = root.join(name);
        std::fs::create_dir_all(&data).unwrap();
        Self { instances: InstanceStore::new(data.join("instances")), snapshots: Snapshots::new(data.join("journal")), data, device: DeviceInfo { name: name.into(), os: "macOS".into() } }
    }

    fn with<T>(&self, act: impl FnOnce(&Context) -> T) -> T {
        let quiet = |_: Option<Activity>| {};
        let prefs = SyncPrefs::default();
        let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        act(&Context { data: &self.data, instances: &self.instances, snapshots: &self.snapshots, prefs: &prefs, device: &self.device, fetch: &NoMods, activity: &quiet, playing: &|_| false, hold: &|_, work| { work(); true }, stop: &|| false, keep_restore_points: 10, now })
    }

    fn sync(&self) -> Overview {
        self.with(|ctx| sync::run(ctx, Scope::Everything).unwrap())
    }

    fn world(&self) -> PathBuf {
        self.instances.game_dir(&self.instances.list()[0].id).unwrap().join("saves/Big")
    }
}

/// Chunks are packed already, so they look like noise; the rest is text.
fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut bytes = Vec::with_capacity(len + 8);
    while bytes.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_le_bytes());
    }
    bytes.truncate(len);
    bytes
}

fn timed<T>(label: &str, work: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let cpu = usage();
    let result = work();
    let after = usage();
    println!("{label:<34} {:>7.2} s  {:>6.2} s cpu  {:>4} MB at most", started.elapsed().as_secs_f64(), after.0 - cpu.0, after.1);
    result
}

/// Processor seconds so far, and the most memory held at once (MB).
fn usage() -> (f64, u64) {
    let out = std::process::Command::new("ps").args(["-o", "cputime=,rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut parts = text.split_whitespace();
    let time = parts.next().unwrap_or("0").split(':').fold(0.0, |sum, part| sum * 60.0 + part.parse::<f64>().unwrap_or(0.0));
    static PEAK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    (time, PEAK.load(std::sync::atomic::Ordering::Relaxed).max(parts.next().and_then(|rss| rss.parse::<u64>().ok()).unwrap_or(0) / 1024))
}

fn main() {
    let megabytes: u64 = std::env::args().nth(1).and_then(|arg| arg.parse().ok()).unwrap_or(300);
    let root = std::env::temp_dir().join(format!("wisp-sync-measure-{}", std::process::id()));
    let cloud = root.join("cloud/Wisp");
    let (a, b) = (Computer::new(&root, "A"), Computer::new(&root, "B"));
    a.instances.create(NewInstance { name: "Big".into(), game_version: "1.21.1".into(), loader: Loader::Fabric, loader_version: None, icon: None }, None, 1).unwrap();
    let world = a.world();
    std::fs::create_dir_all(world.join("region")).unwrap();
    std::fs::create_dir_all(world.join("stats")).unwrap();
    std::fs::write(world.join("level.dat"), b"level").unwrap();
    for n in 0..megabytes / 5 {
        std::fs::write(world.join(format!("region/r.{n}.0.mca")), noise(n + 1, 5_000_000)).unwrap();
    }
    for n in 0..2000 {
        std::fs::write(world.join(format!("stats/{n}.json")), format!("{{\"player\": {n}, \"stats\": [{}]}}", "1, 2, 3, ".repeat(100))).unwrap();
    }
    // Built an hour ago, as far as the files say: only just written ones are read twice.
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for dir in [world.clone(), world.join("region"), world.join("stats")] {
        for entry in std::fs::read_dir(dir).unwrap().flatten().filter(|entry| entry.path().is_file()) {
            std::fs::File::options().write(true).open(entry.path()).unwrap().set_modified(hour_ago).unwrap();
        }
    }
    println!("{megabytes} MB world, {} files", 2001 + megabytes / 5);
    timed("first upload", || a.with(|ctx| sync::connect(ctx, &cloud).unwrap()));
    timed("nothing changed", || a.sync());
    timed("first download", || b.with(|ctx| sync::connect(ctx, &cloud).unwrap()));
    assert!(b.world().join("region/r.0.0.mca").exists());
    timed("nothing changed", || b.sync());
    // An evening: a few regions, some stats.
    for n in 0..4 {
        std::fs::write(a.world().join(format!("region/r.{n}.0.mca")), noise(1000 + n, 5_000_000)).unwrap();
    }
    for n in 0..20 {
        std::fs::write(a.world().join(format!("stats/{n}.json")), b"{}").unwrap();
    }
    timed("sending an evening (20 MB)", || a.sync());
    timed("bringing it", || b.sync());
    assert_eq!(std::fs::read(b.world().join("region/r.1.0.mca")).unwrap(), noise(1001, 5_000_000));
    println!("sync folder {} MB", wisp_core::storage::dir_size(&cloud) / 1_000_000);
    let _ = std::fs::remove_dir_all(&root);
}
