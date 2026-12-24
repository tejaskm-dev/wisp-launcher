//! What the storage page would say about a data folder, and (with "free") what freeing it does.
//! Run it on a copy: `storage_check <folder> [free]`. With HTTPS_PROXY set to a port nothing
//! answers on, it also says which instances could start offline before and after.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

use wisp_core::accounts::{Account, AccountKind};
use wisp_core::instances::InstanceStore;
use wisp_core::launch::{self, GameFiles, LaunchOptions};

/// Whether each instance has every file it needs to start with no internet.
async fn ready(dir: &Path) -> BTreeMap<String, String> {
    let client = wisp_core::http_client().expect("a client");
    let store = InstanceStore::new(dir.join("instances"));
    let mut found = BTreeMap::new();
    for instance in store.list() {
        let (id, game_dir) = (instance.id.clone(), store.game_dir(&instance.id).expect("a folder"));
        let options = LaunchOptions {
            instance,
            game_dir,
            account: Account { id: "a".into(), name: "Tester".into(), uuid: "0".repeat(32), kind: AccountKind::Offline },
            token: None,
            memory_mb: 2048,
            concurrency: 1,
            launcher_version: "check".into(),
            jvm_args: Vec::new(),
            window: Default::default(),
            java_paths: HashMap::new(),
            hooks: Default::default(),
            quick_play: None,
            skin_server: None,
        };
        let said = match launch::prepare(&client, &GameFiles::new(dir), &options, &|_| {}).await {
            Ok(_) => "ready".to_string(),
            Err(error) => format!("needs the internet: {error}").chars().take(110).collect(),
        };
        found.insert(id, said);
    }
    found
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = Path::new(args.get(1).expect("a data folder"));
    let mb = |bytes: u64| bytes as f64 / 1e6;
    let started = Instant::now();
    let report = wisp_core::storage::report(dir);
    println!("measured in {:?}: {:.0} MB in all, {:#?}", started.elapsed(), mb(report.usage.total()), report.usage);
    for item in report.items.iter().take(25) {
        println!("  {:>8.1} MB  shared {:>7.1}  worlds {:>7.1}  mods {:>7.1}  {:?} {} {:?}", mb(item.size), mb(item.shared), mb(item.worlds), mb(item.mods), item.kind, item.name, item.instance_id);
    }
    for round in ["first", "again"] {
        let started = Instant::now();
        let plan = wisp_core::cleanup::plan(dir, &HashSet::new());
        println!("{round} plan in {:?}: {plan:#?}", started.elapsed());
    }
    let offline = std::env::var("HTTPS_PROXY").is_ok();
    if args.get(2).is_some_and(|word| word == "free") {
        let before = if offline { ready(dir).await } else { BTreeMap::new() };
        let started = Instant::now();
        let freed = wisp_core::cleanup::run(dir, &HashSet::new()).expect("freed");
        println!("freed {:.0} MB in {:?}; left: {:?}", mb(freed), started.elapsed(), wisp_core::cleanup::plan(dir, &HashSet::new()));
        println!("now {:.0} MB in all", mb(wisp_core::storage::report(dir).usage.total()));
        if offline {
            let after = ready(dir).await;
            for (id, was) in &before {
                let is = after.get(id).map_or("gone", String::as_str);
                println!("  {} {id}: {was}{}", if is == was { "same   " } else { "CHANGED" }, if is == was { String::new() } else { format!(" -> {is}") });
            }
        }
    }
}
