//! Checks the network parsers against the real services. They need the network, so they are
//! ignored by default: `cargo test -p wisp-core -- --ignored`.

use wisp_core::modrinth::{ProjectType, SearchQuery, SearchSort};
use wisp_core::{feeds, http_client, modrinth, versions};

#[tokio::test]
#[ignore = "needs network access"]
async fn modrinth_returns_featured_modpacks() {
    let client = http_client().unwrap();
    let packs = feeds::featured_modpacks(&client, 3).await.unwrap();
    assert_eq!(packs.len(), 3);
    for pack in &packs {
        assert!(!pack.title.is_empty());
        assert!(pack.downloads > 0);
        println!(
            "{} by {} · {:?} · {:?}",
            pack.title, pack.author, pack.loaders, pack.game_version
        );
    }
}

#[tokio::test]
#[ignore = "needs network access"]
async fn modrinth_search_filters_by_type_and_loader() {
    let client = http_client().unwrap();
    let query = SearchQuery {
        source: Default::default(),
        query: "sodium".into(),
        project_type: ProjectType::Mod,
        sort: SearchSort::Relevance,
        loaders: vec!["fabric".into()],
        categories: vec!["optimization".into()],
        game_version: Some("26.3".into()),
        environment: Some("client".into()),
        offset: 0,
        limit: 5,
    };
    let results = modrinth::search(&client, &query).await.unwrap();
    assert!(results.total > 0);
    assert!(
        results
            .hits
            .iter()
            .all(|hit| hit.project_type == ProjectType::Mod)
    );
    assert!(
        results
            .hits
            .iter()
            .any(|hit| hit.title.to_lowercase().contains("sodium"))
    );
}

#[tokio::test]
#[ignore = "needs network access"]
async fn mojang_returns_latest_release_and_snapshot() {
    let client = http_client().unwrap();
    let notes = feeds::java_news(&client).await.unwrap();
    assert!(notes.iter().any(|note| note.kind == "release"));
    for note in &notes {
        assert!(note.date >= notes.last().unwrap().date, "newest first");
        println!("{} ({}) {}", note.title, note.kind, note.date);
    }
}

#[tokio::test]
#[ignore = "needs network access"]
async fn mojang_lists_versions_and_fabric_supports_the_latest_release() {
    let client = http_client().unwrap();
    let list = versions::game_versions(&client).await.unwrap();
    assert!(
        list.versions
            .iter()
            .any(|version| version.id == list.latest_release)
    );
    let loader = versions::latest_fabric_loader(&client, &list.latest_release)
        .await
        .unwrap();
    println!(
        "latest release {} · Fabric loader {loader:?}",
        list.latest_release
    );
    assert!(loader.is_some());
    assert_eq!(
        versions::latest_fabric_loader(&client, "not-a-version")
            .await
            .unwrap(),
        None
    );
}

/// The whole round against Modrinth itself: mods installed, put away, and back to the byte.
#[tokio::test]
#[ignore = "needs network access"]
async fn an_instance_rests_and_wakes_with_the_same_files() {
    use wisp_core::content::{self, InstallRequest};
    use wisp_core::instances::{InstanceStore, Loader, NewInstance};
    use wisp_core::{inventory, resting};

    let client = http_client().unwrap();
    let root = std::env::temp_dir().join(format!("wisp-live-rest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = InstanceStore::new(root.join("instances"));
    let request = NewInstance { name: "Rests".into(), game_version: "1.21.1".into(), loader: Loader::Fabric, loader_version: None, icon: None };
    let instance = store.create(request, None, 1).unwrap();
    let dir = store.dir_of(&instance.id).unwrap();
    let game = store.game_dir(&instance.id).unwrap();
    for project_id in ["sodium", "lithium"] {
        content::install(&client, &instance, &dir, InstallRequest { project_id, version_id: None, world: None, concurrency: 4, curseforge_key: None }).await.unwrap();
    }
    // One turned off, one of the player's own, and a world and a config that must not move.
    let mods = || -> std::collections::BTreeMap<String, Vec<u8>> { std::fs::read_dir(game.join("mods")).unwrap().flatten().map(|entry| (entry.file_name().to_string_lossy().into_owned(), std::fs::read(entry.path()).unwrap())).collect() };
    let off = mods().into_keys().find(|name| name.starts_with("lithium")).unwrap();
    std::fs::rename(game.join("mods").join(&off), game.join("mods").join(format!("{off}.disabled"))).unwrap();
    std::fs::write(game.join("mods/mine.jar"), b"made by hand").unwrap();
    for (file, bytes) in [("saves/World/level.dat", "world"), ("config/sodium.json", "{}")] {
        std::fs::create_dir_all(game.join(file).parent().unwrap()).unwrap();
        std::fs::write(game.join(file), bytes).unwrap();
    }
    let before = mods();
    let mut scan = inventory::scan(&dir);
    scan.identify(&client, 1).await;
    scan.save(&dir);
    let rested = resting::rest(&client, &store, &instance.id, &scan, 2).await.unwrap();
    println!("{rested:?}");
    assert!(rested.freed > 1_000_000 && rested.kept.len() == 1);
    assert_eq!(mods().into_keys().collect::<Vec<_>>(), ["mine.jar"]);
    assert!(resting::is_resting(&dir) && store.get(&instance.id).unwrap().resting.is_some());
    assert!(resting::wake(&client, &store, &instance.id, 4, &Default::default()).await.unwrap().is_empty());
    assert_eq!(mods(), before);
    assert_eq!(std::fs::read(game.join("saves/World/level.dat")).unwrap(), b"world");
    assert!(game.join("config/sodium.json").is_file() && !resting::is_resting(&dir));
    std::fs::remove_dir_all(root).unwrap();
}

/// A public collection, all of it, into a fresh instance: every mod that has a build arrives with
/// what it needs, and the rest are named.
#[tokio::test]
#[ignore = "needs network access"]
async fn a_collection_goes_into_an_instance() {
    use std::collections::HashSet;
    use wisp_core::instances::{InstanceStore, Loader, NewInstance};
    use wisp_core::{content, inventory};

    let client = http_client().unwrap();
    assert!(modrinth::collection(&client, "zzzzzzzz").await.unwrap().is_none());
    let collection = modrinth::collection(&client, "dUkkAx2x").await.unwrap().unwrap();
    println!("{} · {} projects, first {}", collection.name, collection.projects.len(), collection.projects[0].title);
    let root = std::env::temp_dir().join(format!("wisp-live-collection-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = InstanceStore::new(root.join("instances"));
    let request = NewInstance { name: "Collected".into(), game_version: "26.3".into(), loader: Loader::Fabric, loader_version: None, icon: None };
    let instance = store.create(request, None, 1).unwrap();
    let dir = store.dir_of(&instance.id).unwrap();
    let ids: Vec<String> = collection.projects.iter().map(|project| project.id.clone()).collect();
    let started = std::time::Instant::now();
    let done = content::install_many(&client, &instance, &dir, &ids, &HashSet::new(), 8, &Default::default()).await.unwrap();
    println!("{} added in {:?}; needed too: {:?}; missing: {:?}", done.added.len(), started.elapsed(), done.added.iter().filter(|item| !item.explicit).map(|item| &item.title).collect::<Vec<_>>(), done.missing);
    let asked = done.added.iter().filter(|item| item.explicit).count();
    assert_eq!(asked + done.missing.len() + done.had.len(), ids.len());
    assert_eq!(std::fs::read_dir(store.game_dir(&instance.id).unwrap().join("mods")).unwrap().count(), done.added.len());
    // Again: it has them all, whatever Wisp's own list says.
    let mut scan = inventory::scan(&dir);
    scan.identify(&client, 1).await;
    let again = content::install_many(&client, &instance, &dir, &ids, &scan.project_ids(), 8, &Default::default()).await.unwrap();
    assert!(again.added.is_empty() && again.had.len() == asked, "{again:?}");
    std::fs::remove_dir_all(root).unwrap();
}

/// Moving ahead of some mods turns them off; they wait, and come back on with the right build
/// once there is one (here: on moving back).
#[tokio::test]
#[ignore = "needs network access"]
async fn mods_a_move_turned_off_come_back_when_they_have_a_build() {
    use std::collections::HashSet;
    use wisp_core::instances::{InstanceStore, Loader, NewInstance};
    use wisp_core::{content, inventory, next_version};

    let client = http_client().unwrap();
    let root = std::env::temp_dir().join(format!("wisp-live-next-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let store = InstanceStore::new(root.join("instances"));
    let request = NewInstance { name: "Ahead".into(), game_version: "1.21.4".into(), loader: Loader::Fabric, loader_version: None, icon: None };
    let old = store.create(request, None, 1).unwrap();
    let dir = store.dir_of(&old.id).unwrap();
    let mods = store.game_dir(&old.id).unwrap().join("mods");
    // Sodium, Noisium and Clean F3.
    let collection = modrinth::collection(&client, "dUkkAx2x").await.unwrap().unwrap();
    let ids: Vec<String> = collection.projects.iter().filter(|project| ["Sodium", "Noisium", "Clean F3"].contains(&project.title.as_str())).map(|project| project.id.clone()).collect();
    assert_eq!(ids.len(), 3);
    content::install_many(&client, &old, &dir, &ids, &HashSet::new(), 8, &Default::default()).await.unwrap();
    let files = || {
        let mut names: Vec<String> = std::fs::read_dir(&mods).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    let at_first = files();

    let scan = async || {
        let mut scan = inventory::scan(&dir);
        scan.identify(&client, 1).await;
        scan
    };
    let seen = scan().await;
    let items = seen.items(&old, &dir, None);
    let look = next_version::look(&client, &old, &dir, &seen, &items, "26.3", 5).await.unwrap().unwrap();
    println!("{look:?}");
    assert!(look.loader_ready && !look.all_ready() && look.total as usize == at_first.len());
    assert!(look.without.contains(&"Noisium".to_string()));
    assert_eq!(next_version::last_look(&dir), Some(look));

    let plan = seen.plan_move(&client, &items, "26.3", Loader::Fabric).await.unwrap();
    let new = store.update(&old.id, |instance| instance.game_version = "26.3".into()).unwrap();
    let moved = inventory::apply_move(&client, &new, &dir, &plan, 8, None, 2).await;
    println!("{moved:?}\n{:?}", files());
    assert!(moved.failed.is_empty() && moved.turned_off.contains(&"Noisium".to_string()));
    assert_eq!(next_version::waiting(&dir).len(), moved.turned_off.len());
    // Nothing for 26.3 yet: they keep waiting.
    assert!(next_version::bring_back(&client, &new, &dir, &scan().await, 8, None, 3).await.unwrap().is_empty());
    assert_eq!(next_version::waiting(&dir).len(), moved.turned_off.len());

    let seen = scan().await;
    let plan = seen.plan_move(&client, &seen.items(&new, &dir, None), "1.21.4", Loader::Fabric).await.unwrap();
    let back = store.update(&old.id, |instance| instance.game_version = "1.21.4".into()).unwrap();
    inventory::apply_move(&client, &back, &dir, &plan, 8, None, 4).await;
    let mut on = next_version::bring_back(&client, &back, &dir, &scan().await, 8, None, 5).await.unwrap();
    on.sort();
    let mut off = moved.turned_off.clone();
    off.sort();
    assert_eq!(on, off);
    assert!(next_version::waiting(&dir).is_empty());
    assert_eq!(files(), at_first);
    std::fs::remove_dir_all(root).unwrap();
}

/// Following a friend's setup, with real mods: the whole of it at first, then only what they
/// changed, without touching what the follower added or turned off themselves.
#[tokio::test]
#[ignore = "needs network access"]
async fn a_copy_follows_a_friends_setup() {
    use std::collections::{HashMap, HashSet};
    use wisp_core::instances::{InstanceStore, Loader, NewInstance};
    use wisp_core::{content, inventory, setups};

    let client = http_client().unwrap();
    let root = std::env::temp_dir().join(format!("wisp-live-setups-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (theirs, ours) = (InstanceStore::new(root.join("a/instances")), InstanceStore::new(root.join("b/instances")));
    let new = |version: &str| NewInstance { name: "Together".into(), game_version: version.into(), loader: Loader::Fabric, loader_version: None, icon: None };
    let mut friend = theirs.create(new("1.21.4"), None, 1).unwrap();
    let friend_dir = theirs.dir_of(&friend.id).unwrap();
    let copy = ours.create(new("1.21.4"), None, 1).unwrap();
    let copy_dir = ours.dir_of(&copy.id).unwrap();
    let files = |store: &InstanceStore, id: &str| {
        let mut names: Vec<String> = std::fs::read_dir(store.game_dir(id).unwrap().join("mods")).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    let collection = modrinth::collection(&client, "dUkkAx2x").await.unwrap().unwrap();
    let id_of = |title: &str| collection.projects.iter().find(|project| project.title == title).unwrap().id.clone();
    content::install_many(&client, &friend, &friend_dir, &[id_of("Sodium"), id_of("Lithium"), id_of("FerriteCore")], &HashSet::new(), 8, &Default::default()).await.unwrap();
    std::fs::write(theirs.game_dir(&friend.id).unwrap().join("mods/homemade.jar"), b"PK").unwrap();

    let setup = async |instance: &wisp_core::instances::Instance| {
        let mut scan = inventory::scan(&friend_dir);
        scan.identify(&client, 1).await;
        setups::Setup::of("s", instance, &scan)
    };
    let first = setup(&friend).await;
    assert_eq!((first.files.len(), first.own.clone()), (3, vec!["homemade.jar".to_string()]));
    let started = std::time::Instant::now();
    let done = setups::bring(&client, &copy_dir, &first, &HashMap::new(), true, 8, &Default::default(), 2).await.unwrap();
    println!("first: {done:?} in {:?}", started.elapsed());
    assert_eq!((done.added, done.removed, done.lost.len()), (3, 0, 0));
    assert_eq!(files(&ours, &copy.id).len(), 3);

    // The follower adds Dynamic FPS and turns Lithium off; the friend moves to 26.3 and drops FerriteCore.
    content::install_many(&client, &copy, &copy_dir, &[id_of("Dynamic FPS")], &HashSet::new(), 8, &Default::default()).await.unwrap();
    let lithium = files(&ours, &copy.id).into_iter().find(|name| name.starts_with("lithium")).unwrap();
    inventory::set_enabled(&copy_dir, &format!("mods/{lithium}"), false).unwrap();
    let mut scan = inventory::scan(&friend_dir);
    scan.identify(&client, 1).await;
    let plan = scan.plan_move(&client, &scan.items(&friend, &friend_dir, None), "26.3", Loader::Fabric).await.unwrap();
    friend.game_version = "26.3".into();
    inventory::apply_move(&client, &friend, &friend_dir, &plan, 8, None, 3).await;
    let ferrite = files(&theirs, &friend.id).into_iter().find(|name| name.starts_with("ferrite")).unwrap();
    inventory::remove(&friend_dir, &format!("mods/{ferrite}"), 4).unwrap();
    let second = setup(&friend).await;
    let mut copy = copy;
    let done = setups::bring(&client, &copy_dir, &second, &done.files, false, 8, &Default::default(), 5).await.unwrap();
    println!("then: {done:?}\ntheirs {:?}\nours {:?}", files(&theirs, &friend.id), files(&ours, &copy.id));
    let ours_now = files(&ours, &copy.id);
    assert!(second.files.iter().all(|file| ours_now.iter().any(|name| name.starts_with(file.path.trim_start_matches("mods/")))), "everything of theirs is here");
    assert!(ours_now.iter().filter(|name| name.starts_with("lithium")).all(|name| name.ends_with("26.3.jar.disabled")), "what the follower turned off stays off");
    assert!(ours_now.iter().any(|name| name.starts_with("dynamic")), "what the follower added stays");
    assert!(!ours_now.iter().any(|name| name.starts_with("ferrite")));
    assert_eq!(ours_now.iter().filter(|name| name.starts_with("sodium")).count(), 1);
    copy.game_version = "26.3".into();
    let moved = setups::move_own(&client, &copy, &copy_dir, &second, 8, None, 6).await.unwrap();
    println!("own: {moved:?}\n{:?}", files(&ours, &copy.id));
    assert!(moved.failed.is_empty() && moved.updated.contains(&"Dynamic FPS".to_string()));
    assert!(files(&ours, &copy.id).iter().all(|name| name.contains("26.3") || !name.starts_with("dynamic") && !name.starts_with("fabric-api")));
    // Nothing changed since: nothing to do.
    let again = setups::bring(&client, &copy_dir, &second, &done.files, false, 8, &Default::default(), 6).await.unwrap();
    assert_eq!((again.added, again.removed), (0, 0));
    std::fs::remove_dir_all(root).unwrap();
}

/// Phones on a server: what they come in through goes in, once, and Geyser's settings with it.
/// `WISP_PHONES_DIR` keeps the folders, to run real servers on.
#[tokio::test]
#[ignore = "downloads from GeyserMC and Modrinth"]
async fn phones_get_what_they_need() {
    use wisp_core::hosting::phones::{self, Phones, Way};
    use wisp_core::hosting::software::Software;
    let root = std::env::var_os("WISP_PHONES_DIR").map_or_else(|| std::env::temp_dir().join(format!("wisp-phones-live-{}", std::process::id())), std::path::PathBuf::from);
    let client = http_client().unwrap();
    let server = |loader: &str, version: &str, software: Option<Software>| -> wisp_core::hosting::HostedServer {
        let mut server: wisp_core::hosting::HostedServer = serde_json::from_value(serde_json::json!({ "id": "x", "name": "Test", "gameVersion": version, "loader": loader, "loaderVersion": null, "created": 0 })).unwrap();
        server.software = software;
        server
    };
    let one = async |name: &str, server: wisp_core::hosting::HostedServer, port: u16| {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let mut set_up = Phones { port, ..Phones::default() };
        let came = phones::install(&client, &server, &dir, &mut set_up).await.unwrap();
        println!("{name}: {came:?}, {:?}, {:?}", set_up.files, set_up.builds);
        let again = phones::install(&client, &server, &dir, &mut set_up).await.unwrap();
        assert!(again.is_empty(), "nothing newer a moment later: {again:?}");
        phones::write_config(&server, &dir, port, Way::Here).unwrap();
        (server, dir, set_up)
    };
    let (paper, fabric) = tokio::join!(one("paper", server("vanilla", "1.21.4", Some(Software::Paper)), 19197), one("fabric", server("fabric", "26.3", None), 19198));
    assert_eq!(paper.2.files.len(), 3, "Geyser, Floodgate and ViaVersion");
    assert_eq!(fabric.2.files.len(), 2, "Geyser and Floodgate; Fabric API isn't theirs to take out");
    let old = phones::install(&client, &server("fabric", "1.21.4", None), &root.join("old"), &mut Phones::default()).await;
    println!("Fabric 1.21.4: {old:?}");
    assert!(old.is_err());
    if let Some(mods) = std::env::var_os("WISP_PHONES_MODS") {
        let lacking = phones::mods_phones_lack(&client, &server("fabric", "26.3", None), &std::path::PathBuf::from(mods)).await;
        println!("phones lack: {lacking:?}");
    }
    if std::env::var_os("WISP_PHONES_DIR").is_none() {
        std::fs::remove_dir_all(&root).unwrap();
    }
}
