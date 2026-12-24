use std::cell::RefCell;
use std::path::{Path, PathBuf};

use super::*;
use crate::instances::InstanceStore;

/// A computer of its own, with nothing on it yet.
struct Computer(PathBuf);

impl Computer {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("wisp-launchers-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self(root.canonicalize().unwrap())
    }

    fn places(&self) -> Places {
        Places { home: self.0.join("home"), data: self.0.join("data"), local: self.0.join("local"), apps: vec![self.0.join("apps")] }
    }

    fn put(&self, path: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, contents).unwrap();
        path
    }

    /// A game folder with some of everything.
    fn game(&self, at: &str) {
        self.put(&format!("{at}/saves/Cherry Hills/level.dat"), "not really a level");
        self.put(&format!("{at}/saves/Cherry Hills/region/r.0.0.mca"), "land");
        self.put(&format!("{at}/saves/Old/level.dat"), "old");
        self.put(&format!("{at}/mods/sodium.jar"), "sodium");
        self.put(&format!("{at}/mods/off.jar.disabled"), "off");
        self.put(&format!("{at}/config/sodium.json"), "{}");
        self.put(&format!("{at}/resourcepacks/Faithful.zip"), "pack");
        self.put(&format!("{at}/screenshots/a.png"), "picture");
        self.put(&format!("{at}/options.txt"), "fov:0.5\n");
        self.put(&format!("{at}/logs/latest.log"), "log");
    }

    fn found(&self, kind: Kind) -> Launcher {
        find(&self.places()).into_iter().find(|launcher| launcher.kind == kind).unwrap_or_else(|| panic!("{kind:?} wasn't found"))
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn about(setup: &Setup) -> (&str, Option<&str>, Loader, Option<&str>) {
    (&setup.name, setup.game_version.as_deref(), setup.loader, setup.loader_version.as_deref())
}

/// Every file under a folder with what's in it.
fn contents(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            if entry.path().is_dir() { folders.push(entry.path()) } else { found.push((entry.path(), std::fs::read(entry.path()).unwrap())) }
        }
    }
    found.sort();
    found
}

const ALL: fn(&Setup) -> Wish = |setup| Wish { setup: setup.id.clone(), name: None, worlds: None, mods: true, packs: true, screenshots: true, settings: true, servers: true };

#[test]
fn reads_what_versions_are_called() {
    let read = |name: &str| {
        let (game, loader, build) = super::read::version_name(name);
        (game.unwrap_or_default(), loader, build.unwrap_or_default())
    };
    for (name, game, loader, build) in [
        ("1.20.1", "1.20.1", Loader::Vanilla, ""),
        ("26.3", "26.3", Loader::Vanilla, ""),
        ("25w14a", "25w14a", Loader::Vanilla, ""),
        ("fabric-loader-0.16.10-1.21.4", "1.21.4", Loader::Fabric, "0.16.10"),
        ("fabric-loader-0.16.10-1.21-pre1", "1.21-pre1", Loader::Fabric, "0.16.10"),
        ("quilt-loader-0.26.0-1.20.1", "1.20.1", Loader::Quilt, "0.26.0"),
        ("1.20.1-forge-47.2.0", "1.20.1", Loader::Forge, "47.2.0"),
        ("1.7.10-Forge10.13.4.1614-1.7.10", "1.7.10", Loader::Forge, "10.13.4.1614"),
        ("neoforge-21.1.72", "1.21.1", Loader::NeoForge, "21.1.72"),
        ("neoforge-26.3.0.103", "26.3", Loader::NeoForge, "26.3.0.103"),
        ("forge-47.2.0", "", Loader::Forge, "47.2.0"),
        ("fabric-0.15.11-1.20.1", "1.20.1", Loader::Fabric, "0.15.11"),
        ("latest-release", "", Loader::Vanilla, ""),
        ("1.20.1-OptiFine_HD_U_I6", "", Loader::Vanilla, ""),
    ] {
        assert_eq!(read(name), (game.to_string(), loader, build.to_string()), "{name}");
    }
}

#[test]
fn finds_prism_instances_where_its_settings_say() {
    let computer = Computer::new("prism");
    let elsewhere = computer.0.join("elsewhere");
    computer.put("data/PrismLauncher/prismlauncher.cfg", format!("[General]\nInstanceDir={}\n", elsewhere.display()));
    computer.put("elsewhere/pack/instance.cfg", "[General]\nname=\"My \\\"best\\\" pack\"\nlastLaunchTime=1766000000000\nOverrideMemory=true\nMaxMemAlloc=6144\n");
    computer.put("elsewhere/pack/mmc-pack.json", r#"{"components":[{"uid":"org.lwjgl3","version":"3.3.3"},{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.72"}],"formatVersion":1}"#);
    computer.game("elsewhere/pack/minecraft");
    computer.put("elsewhere/instgroups.json", "{}");
    let prism = computer.found(Kind::Prism);
    assert_eq!(prism.setups.len(), 1);
    let setup = &prism.setups[0];
    assert_eq!(about(setup), ("My \"best\" pack", Some("1.21.1"), Loader::NeoForge, Some("21.1.72")));
    assert_eq!((setup.mods, setup.packs, setup.screenshots, setup.worlds.len(), setup.settings, setup.memory_mb), (2, 1, 1, 2, true, Some(6144)));
    assert_eq!(setup.last_played, Some(1_766_000_000_000));
}

#[test]
fn reads_modrinths_database_before_and_after_it_changed() {
    for (tag, tables) in [
        ("now", "CREATE TABLE instances (id TEXT, path TEXT, applied_content_set_id TEXT, name TEXT, icon_path TEXT, last_played INTEGER);
            CREATE TABLE instance_content_sets (id TEXT, game_version TEXT, loader TEXT, loader_version TEXT);
            INSERT INTO instances VALUES ('a', 'Cobble', 'set', 'Cobblemon', NULL, 1766000000);
            INSERT INTO instance_content_sets VALUES ('set', '1.21.1', 'fabric', '0.16.10'), ('unused', '1.0', 'forge', '1');"),
        ("before", "CREATE TABLE profiles (path TEXT, name TEXT, icon_path TEXT, game_version TEXT, mod_loader TEXT, mod_loader_version TEXT, last_played INTEGER);
            INSERT INTO profiles VALUES ('Cobble', 'Cobblemon', NULL, '1.21.1', 'fabric', '0.16.10', 1766000000);"),
    ] {
        let computer = Computer::new(&format!("modrinth-{tag}"));
        computer.game("data/ModrinthApp/profiles/Cobble");
        let app = computer.0.join("data/ModrinthApp");
        // Left open, as when the app is running: the newest rows are only beside the database.
        let database = rusqlite::Connection::open(app.join("app.db")).unwrap();
        database.pragma_update(None, "journal_mode", "WAL").unwrap();
        database.execute_batch(&format!("CREATE TABLE settings (custom_dir TEXT); INSERT INTO settings VALUES (NULL); {tables}")).unwrap();
        let before = contents(&app);
        let modrinth = computer.found(Kind::Modrinth);
        assert_eq!(about(&modrinth.setups[0]), ("Cobblemon", Some("1.21.1"), Loader::Fabric, Some("0.16.10")), "{tag}");
        assert_eq!(modrinth.setups[0].last_played, Some(1_766_000_000_000));
        assert_eq!(contents(&app), before, "looking changed something");
    }
}

#[test]
fn reads_curseforge_atlauncher_gdlauncher_and_ftb() {
    let computer = Computer::new("json");
    computer.put("home/curseforge/minecraft/Instances/ATM/minecraftinstance.json", r#"{"name":"All the Mods","gameVersion":"1.20.1","lastPlayed":"2025-12-17T19:33:20.000Z","isMemoryOverride":true,"allocatedMemory":8192,"baseModLoader":{"name":"forge-47.2.0","minecraftVersion":"1.20.1"}}"#);
    computer.put("data/ATLauncher/instances/Sky/instance.json", r#"{"id":"1.19.2","launcher":{"name":"Skyblock","loaderVersion":{"type":"Forge","version":"43.3.0","rawVersion":"1.19.2-43.3.0"}}}"#);
    computer.put("data/gdlauncher_carbon/data/instances/Test/instance.json", r#"{"_version":"1","name":"Quilted","last_played":"2025-12-17T19:33:20Z","game_configuration":{"version":{"release":"1.20.4","modloaders":[{"type":"Quilt","version":"0.26.0"}]},"memory":null}}"#);
    computer.put("home/.ftba/instances/1234/instance.json", r#"{"name":"FTB Skies","mcVersion":"1.19.2","modLoader":"1.19.2-forge-43.4.0","lastPlayed":1766000000,"memory":6000}"#);
    // One that isn't an instance, and one that's broken.
    computer.put("home/.ftba/instances/.localCache/x.json", "{}");
    computer.put("data/ATLauncher/instances/Broken/instance.json", "{ nope");

    assert_eq!(about(&computer.found(Kind::CurseForge).setups[0]), ("All the Mods", Some("1.20.1"), Loader::Forge, Some("47.2.0")));
    assert_eq!(computer.found(Kind::CurseForge).setups[0].last_played, Some(1_766_000_000_000));
    assert_eq!(computer.found(Kind::CurseForge).setups[0].memory_mb, Some(8192));
    let atlauncher = computer.found(Kind::AtLauncher);
    assert_eq!((atlauncher.setups.len(), about(&atlauncher.setups[0])), (1, ("Skyblock", Some("1.19.2"), Loader::Forge, Some("43.3.0"))));
    let gdlauncher = computer.found(Kind::GdLauncher);
    assert_eq!(about(&gdlauncher.setups[0]), ("Quilted", Some("1.20.4"), Loader::Quilt, Some("0.26.0")));
    assert!(gdlauncher.setups[0].game_dir.ends_with("Test/instance"));
    let ftb = computer.found(Kind::Ftb);
    assert_eq!((ftb.setups.len(), about(&ftb.setups[0])), (1, ("FTB Skies", Some("1.19.2"), Loader::Forge, Some("43.4.0"))));
}

#[test]
fn launchers_that_share_minecrafts_folder_offer_it_once() {
    let computer = Computer::new("official");
    let own = computer.0.join("home/Modded");
    computer.game("data/minecraft");
    computer.game("home/Modded");
    computer.put(
        "data/minecraft/launcher_profiles.json",
        serde_json::json!({ "profiles": {
            "a": { "name": "", "type": "latest-release", "lastVersionId": "latest-release", "lastUsed": "2025-12-01T10:00:00.000Z" },
            "b": { "name": "", "lastVersionId": "1.21.4", "lastUsed": "2025-12-17T10:00:00.000Z" },
            "c": { "name": "Modded", "lastVersionId": "My build", "gameDir": own, "lastUsed": "2025-11-17T10:00:00.000Z" },
        } })
        .to_string(),
    );
    computer.put("data/minecraft/versions/My build/My build.json", r#"{"inheritsFrom":"1.20.1"}"#);
    computer.put("data/minecraft/sklauncher/x", "");
    let all = find(&computer.places());
    assert_eq!(all.iter().map(|launcher| launcher.kind).collect::<Vec<_>>(), [Kind::Official, Kind::SkLauncher]);
    assert_eq!(all[0].setups.iter().map(about).collect::<Vec<_>>(), [("Minecraft", Some("1.21.4"), Loader::Vanilla, None), ("Modded", Some("1.20.1"), Loader::Vanilla, None)]);
    assert_eq!((all[1].same_as.as_ref(), all[1].setups.len()), (Some(&all[0].id), 0));
}

#[test]
fn an_empty_folder_isnt_the_official_launcher() {
    let computer = Computer::new("empty");
    computer.put("data/minecraft/launcher_profiles.json", r#"{"profiles":{}}"#);
    computer.put("data/minecraft/sklauncher/x", "");
    let all = find(&computer.places());
    assert_eq!(all.iter().map(|launcher| (launcher.kind, launcher.same_as.is_none())).collect::<Vec<_>>(), [(Kind::SkLauncher, true)]);
    assert!(find(&Places { home: computer.0.join("nobody"), data: computer.0.join("nobody"), local: computer.0.join("nobody"), apps: Vec::new() }).is_empty());
}

#[test]
fn a_picked_folder_can_be_a_launcher_an_instance_or_a_game() {
    let computer = Computer::new("picked");
    computer.put("portable/instances/one/instance.cfg", "name=One\n");
    computer.put("portable/instances/one/mmc-pack.json", r#"{"components":[{"uid":"net.minecraft","version":"1.20.1"}]}"#);
    computer.game("portable/instances/one/.minecraft");
    computer.game("bare");
    computer.put("nothing/readme.txt", "hello");
    for path in ["portable", "portable/instances", "portable/instances/one"] {
        let found = look_in(&computer.0.join(path)).unwrap_or_else(|| panic!("{path}"));
        assert_eq!(found.setups.iter().map(about).collect::<Vec<_>>(), [("One", Some("1.20.1"), Loader::Vanilla, None)], "{path}");
    }
    let bare = look_in(&computer.0.join("bare")).unwrap();
    assert_eq!((bare.setups[0].name.as_str(), bare.setups[0].worlds.len(), bare.setups[0].game_version.as_deref()), ("bare", 2, None));
    assert!(look_in(&computer.0.join("nothing")).is_none());
}

#[test]
fn brings_everything_and_leaves_the_original_as_it_was() {
    let computer = Computer::new("bring");
    computer.put("home/curseforge/minecraft/Instances/ATM/minecraftinstance.json", r#"{"name":"All the Mods","baseModLoader":{"name":"forge-47.2.0","minecraftVersion":"1.20.1"}}"#);
    let at = "home/curseforge/minecraft/Instances/ATM";
    computer.game(at);
    computer.put(&format!("{at}/kubejs/startup.js"), "js");
    computer.put(&format!("{at}/launcher_accounts.json"), "secret");
    computer.put(&format!("{at}/launcher_accounts_microsoft_store.json"), "secret");
    computer.put(&format!("{at}/TlauncherProfiles.json"), "secret");
    let before = contents(&computer.0.join("home"));
    let setup = computer.found(Kind::CurseForge).setups.remove(0);
    let sizes = measure(&setup);
    assert_eq!((sizes.worlds.values().copied().collect::<Vec<_>>(), sizes.mods, sizes.packs, sizes.screenshots), (vec![22, 3], 6 + 3 + 2 + 2, 4, 7));
    let store = InstanceStore::new(computer.0.join("wisp"));
    let steps = RefCell::new(Vec::new());
    let brought = bring_over(&store, &setup, &ALL(&setup), "1.20.1".into(), Some("47.2.0".into()), 5, &|step| {
        steps.borrow_mut().push((step.done_bytes, step.total_bytes));
        Ok(())
    }).unwrap();
    assert_eq!((brought.worlds, brought.skipped.len(), brought.instance.name.as_str(), brought.instance.loader), (2, 0, "All the Mods", Loader::Forge));

    let game = store.game_dir(&brought.instance.id).unwrap();
    let mut names: Vec<String> = contents(&game).into_iter().map(|(path, _)| path.strip_prefix(&game).unwrap().to_string_lossy().replace('\\', "/")).collect();
    names.sort();
    assert_eq!(names, ["config/sodium.json", "kubejs/startup.js", "mods/off.jar.disabled", "mods/sodium.jar", "options.txt", "resourcepacks/Faithful.zip", "saves/Cherry Hills/level.dat", "saves/Cherry Hills/region/r.0.0.mca", "saves/Old/level.dat", "screenshots/a.png"]);
    assert_eq!(contents(&computer.0.join("home")), before, "the original changed");
    // What Wisp's copy does later stays its own.
    std::fs::write(game.join("mods/sodium.jar"), "newer").unwrap();
    assert_eq!(contents(&computer.0.join("home")), before, "the copies share their contents");

    let steps = steps.into_inner();
    assert!(steps.windows(2).all(|pair| pair[0].0 <= pair[1].0) && steps.last().is_some_and(|(done, total)| done == total && *total > 0), "{steps:?}");
    assert_eq!(already(&store).get(&setup.id), Some(&brought.instance.id));
    assert_eq!(store.list().len(), 1);
}

#[test]
fn brings_only_what_was_chosen() {
    let computer = Computer::new("choose");
    computer.game("bare");
    let setup = look_in(&computer.0.join("bare")).unwrap().setups.remove(0);
    let store = InstanceStore::new(computer.0.join("wisp"));
    let wish = Wish { name: Some(" Mine ".into()), worlds: Some(vec!["Old".into(), "../../bare".into()]), mods: false, packs: false, screenshots: false, settings: true, servers: false, ..ALL(&setup) };
    let brought = bring_over(&store, &setup, &wish, "26.3".into(), None, 5, &|_| Ok(())).unwrap();
    let game = store.game_dir(&brought.instance.id).unwrap();
    let names: Vec<_> = contents(&game).into_iter().map(|(path, _)| path.strip_prefix(&game).unwrap().to_path_buf()).collect();
    assert_eq!(names, [PathBuf::from("options.txt"), PathBuf::from("saves/Old/level.dat")]);
    assert_eq!(brought.instance.name, "Mine");
}

#[test]
fn one_that_cant_be_finished_leaves_nothing() {
    let computer = Computer::new("half");
    computer.game("bare");
    let setup = look_in(&computer.0.join("bare")).unwrap().setups.remove(0);
    let store = InstanceStore::new(computer.0.join("wisp"));
    let nameless = Setup { name: " ".into(), ..setup.clone() };
    assert!(bring_over(&store, &nameless, &ALL(&nameless), "26.3".into(), None, 5, &|_| Ok(())).is_err());
    // Stopped partway.
    let stop = |step: Step| if step.done_bytes > 0 { Err(std::io::Error::other("stopped")) } else { Ok(()) };
    assert!(bring_over(&store, &setup, &ALL(&setup), "26.3".into(), None, 5, &stop).is_err());
    assert!(store.list().is_empty());
    assert!(contents(store.root()).is_empty(), "something was left behind");
}

#[test]
fn takes_the_right_picture_out_of_an_icns() {
    let png = |size: u32| {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(size, size).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    };
    let mut icns = b"icns\0\0\0\0".to_vec();
    for (name, one) in [(b"is32", b"old and packed".to_vec()), (b"ic07", png(128)), (b"ic10", png(1024)), (b"ic09", png(512))] {
        icns.extend(name);
        icns.extend((one.len() as u32 + 8).to_be_bytes());
        icns.extend(one);
    }
    assert_eq!(super::icon::from_icns(&icns), Some(&png(512)[..]));
    assert_eq!(super::icon::from_icns(b"icns"), None);
    assert_eq!(super::icon::from_exe(b"MZ, but nothing else"), None);
}
