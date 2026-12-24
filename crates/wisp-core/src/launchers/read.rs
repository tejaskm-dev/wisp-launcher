//! How each launcher writes down its instances.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Kind, Setup};
use crate::instances::Loader;
use crate::loaders::neoforge_game_version;

/// The instances of a launcher whose folder this is, the last played first.
pub fn setups(kind: Kind, folder: &Path) -> Vec<Setup> {
    let mut setups = match kind {
        Kind::Official | Kind::SkLauncher | Kind::TLauncher | Kind::Lunar | Kind::Feather => minecraft(folder),
        Kind::Prism | Kind::PolyMc | Kind::MultiMc => {
            let mut found = each(&prism_instances(folder), prism);
            for setup in &mut found {
                setup.icon = setup.icon.take().and_then(|key| super::icon::picture(&folder.join("icons").join(format!("{key}.png"))));
            }
            found
        }
        Kind::Modrinth => modrinth(folder),
        Kind::CurseForge => each(&folder.join("Instances"), curseforge),
        Kind::AtLauncher => each(&folder.join("instances"), atlauncher),
        Kind::GdLauncher => each(&folder.join("instances"), gdlauncher),
        Kind::Ftb => each(&folder.join("instances"), ftb),
        Kind::Folder => any(folder),
    };
    setups.sort_by_key(|setup| std::cmp::Reverse(setup.last_played));
    setups
}

/// Whatever a picked folder turns out to be.
pub fn any(folder: &Path) -> Vec<Setup> {
    // A launcher's own folder, or the folder its instances are in.
    if folder.join("app.db").is_file() {
        return setups(Kind::Modrinth, folder);
    }
    if folder.join("launcher_profiles.json").is_file() {
        return minecraft(folder);
    }
    if let Some(one) = instance(folder) {
        return vec![one];
    }
    for inside in ["", "instances", "Instances", "minecraft/Instances", "data/instances", "profiles"] {
        let found = each(&folder.join(inside), instance);
        if !found.is_empty() {
            return found;
        }
    }
    // A bare game folder: worlds or mods, and nothing that says which version.
    let setup = Setup { id: text(folder), name: named(folder), game_dir: folder.to_path_buf(), ..Setup::default() };
    let mut setup = setup.counted();
    if setup.worlds.is_empty() && setup.mods == 0 {
        return Vec::new();
    }
    setup.game_version = version_of_worlds(&setup);
    vec![setup]
}

/// One instance, of whichever launcher wrote it.
fn instance(folder: &Path) -> Option<Setup> {
    prism(folder).or_else(|| curseforge(folder)).or_else(|| atlauncher(folder)).or_else(|| gdlauncher(folder)).or_else(|| ftb(folder))
}

fn each(folder: &Path, read: impl Fn(&Path) -> Option<Setup>) -> Vec<Setup> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).filter_map(|path| read(&path)).collect()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn named(folder: &Path) -> String {
    folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "Minecraft".into())
}

fn json(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()
}

fn string(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
}

fn loader(name: &str) -> Option<Loader> {
    match name.to_ascii_lowercase().replace(['-', '_', ' '], "").as_str() {
        "fabric" | "fabricloader" => Some(Loader::Fabric),
        "quilt" | "quiltloader" => Some(Loader::Quilt),
        "forge" => Some(Loader::Forge),
        "neoforge" => Some(Loader::NeoForge),
        _ => None,
    }
}

/// "2025-06-01T12:30:00.000Z" as Unix milliseconds. (Offsets are ignored: this only sorts.)
fn moment(text: &str) -> Option<i64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let seconds = number(11, 13).unwrap_or(0) * 3600 + number(14, 16).unwrap_or(0) * 60 + number(17, 19).unwrap_or(0);
    // Days since 1970, counting years from March so a leap day comes last.
    let (year, month) = if month <= 2 { (year - 1, month + 9) } else { (year, month - 3) };
    let days = 365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + (153 * month + 2) / 5 + day - 1 - 719_468;
    (year > 1970).then_some((days * 86_400 + seconds) * 1000)
}

/// What a version's name says it is: "1.20.1", "fabric-loader-0.16.10-1.20.1",
/// "1.20.1-forge-47.2.0", "neoforge-21.1.72", or CurseForge's "forge-47.2.0".
pub(super) fn version_name(name: &str) -> (Option<String>, Loader, Option<String>) {
    let some = |text: &str| (!text.is_empty()).then(|| text.to_string());
    let lower = name.to_ascii_lowercase();
    for (start, loader) in [("fabric-loader-", Loader::Fabric), ("quilt-loader-", Loader::Quilt), ("fabric-", Loader::Fabric), ("quilt-", Loader::Quilt)] {
        if lower.starts_with(start) {
            let rest = &name[start.len()..];
            let (build, game) = rest.split_once('-').unwrap_or((rest, ""));
            return (some(game), loader, some(build));
        }
    }
    if let Some(at) = lower.find("neoforge-") {
        let build = &name[at + "neoforge-".len()..];
        return (neoforge_game_version(build).or_else(|| some(name[..at].trim_end_matches('-'))), Loader::NeoForge, some(build));
    }
    if let Some(at) = lower.find("forge") {
        let game = name[..at].trim_end_matches('-');
        let build = name[at + "forge".len()..].trim_start_matches('-');
        // Old ones say the game's version on both sides.
        let build = build.strip_suffix(game).filter(|_| !game.is_empty()).unwrap_or(build).trim_end_matches('-');
        return (some(game), Loader::Forge, some(build));
    }
    // Releases, and snapshots such as "25w14a".
    let plain = name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')) && !lower.contains("optifine");
    (plain.then(|| name.to_string()), Loader::Vanilla, None)
}

/// The newest version the worlds in a folder were last played in.
fn version_of_worlds(setup: &Setup) -> Option<String> {
    crate::worlds::list_info(&setup.game_dir).into_iter().max_by_key(|world| world.last_played).and_then(|world| world.version)
}

// ── Minecraft's own folder ──

/// The official launcher's installations. Most play from the one folder, which makes one instance
/// (of the last played one's version); those with a folder of their own make one each.
fn minecraft(folder: &Path) -> Vec<Setup> {
    let profiles = ["launcher_profiles.json", "launcher_profiles_microsoft_store.json"].iter().find_map(|file| json(&folder.join(file)));
    let mut profiles: Vec<Value> = profiles.and_then(|all| all.get("profiles")?.as_object().map(|profiles| profiles.values().cloned().collect())).unwrap_or_default();
    let played = |profile: &Value| profile["lastUsed"].as_str().and_then(moment);
    profiles.sort_by_key(|profile| std::cmp::Reverse(played(profile)));
    let mut found: Vec<Setup> = Vec::new();
    for profile in &profiles {
        let game_dir = string(&profile["gameDir"]).map(PathBuf::from).filter(|dir| dir.is_absolute() && dir.is_dir()).unwrap_or_else(|| folder.to_path_buf());
        if found.iter().any(|setup| setup.game_dir == game_dir) {
            continue;
        }
        let (game_version, loader, loader_version) = string(&profile["lastVersionId"]).map(|id| version_in(folder, &id)).unwrap_or_default();
        let own = game_dir != folder;
        let name = string(&profile["name"]).filter(|_| own).unwrap_or_else(|| if own { named(&game_dir) } else { "Minecraft".into() });
        let icon = profile["icon"].as_str().filter(|icon| icon.starts_with("data:image/") && icon.len() < 400_000).map(str::to_string);
        found.push(Setup { id: text(&game_dir), name, game_version, loader, loader_version, icon: icon.filter(|_| own), last_played: played(profile), game_dir, ..Setup::default() });
    }
    if !found.iter().any(|setup| setup.game_dir == folder) {
        found.push(Setup { id: text(folder), name: "Minecraft".into(), game_dir: folder.to_path_buf(), ..Setup::default() });
    }
    found
        .into_iter()
        .map(Setup::counted)
        .filter(Setup::holds_something)
        .map(|mut setup| {
            if setup.game_version.is_none() {
                setup.game_version = version_of_worlds(&setup);
            }
            setup
        })
        .collect()
}

/// A version by its name, or by its own file when the name says nothing ("My OptiFine build").
fn version_in(folder: &Path, id: &str) -> (Option<String>, Loader, Option<String>) {
    let read = version_name(id);
    if read.0.is_some() || id.starts_with("latest-") {
        return read;
    }
    let file = json(&folder.join("versions").join(id).join(format!("{id}.json")));
    let parent = file.as_ref().and_then(|file| string(&file["inheritsFrom"]));
    (parent.or(read.0), read.1, read.2)
}

// ── Prism Launcher, PolyMC, MultiMC ──

/// "name=My pack" lines, without the quotes newer versions put around some.
fn setting(text: &str, key: &str) -> Option<String> {
    let value = text.lines().find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('=')).map(str::trim)?;
    let value = value.strip_prefix('"').and_then(|value| value.strip_suffix('"')).map_or_else(|| value.to_string(), |value| value.replace("\\\"", "\"").replace("\\\\", "\\"));
    (!value.is_empty()).then_some(value)
}

/// Where its instances are: beside its settings, unless those say elsewhere.
fn prism_instances(folder: &Path) -> PathBuf {
    let chosen = ["prismlauncher.cfg", "polymc.cfg", "multimc.cfg"].iter().find_map(|file| setting(&std::fs::read_to_string(folder.join(file)).ok()?, "InstanceDir"));
    folder.join(chosen.unwrap_or_else(|| "instances".into()))
}

fn prism(folder: &Path) -> Option<Setup> {
    let cfg = std::fs::read_to_string(folder.join("instance.cfg")).ok()?;
    let pack = json(&folder.join("mmc-pack.json"))?;
    let (mut game_version, mut loader, mut loader_version) = (None, Loader::Vanilla, None);
    for part in pack["components"].as_array()? {
        let version = string(&part["version"]).or_else(|| string(&part["cachedVersion"]));
        let mods = match part["uid"].as_str().unwrap_or_default() {
            "net.minecraft" => {
                game_version = version;
                continue;
            }
            "net.fabricmc.fabric-loader" => Loader::Fabric,
            "org.quiltmc.quilt-loader" => Loader::Quilt,
            "net.minecraftforge" => Loader::Forge,
            "net.neoforged" | "net.neoforged.neoforge" => Loader::NeoForge,
            _ => continue,
        };
        if part["disabled"].as_bool() != Some(true) {
            (loader, loader_version) = (mods, version);
        }
    }
    let game_dir = ["minecraft", ".minecraft"].map(|name| folder.join(name)).into_iter().find(|dir| dir.is_dir())?;
    let memory = setting(&cfg, "OverrideMemory").is_some_and(|on| on == "true").then(|| setting(&cfg, "MaxMemAlloc")?.parse().ok()).flatten();
    let setup = Setup {
        id: text(folder),
        name: setting(&cfg, "name").unwrap_or_else(|| named(folder)),
        game_version,
        loader,
        loader_version,
        game_dir,
        // Its name here; `setups` turns it into the picture.
        icon: setting(&cfg, "iconKey").filter(|key| key != "default" && !key.contains(['/', '\\'])),
        last_played: setting(&cfg, "lastLaunchTime").and_then(|at| at.parse().ok()),
        memory_mb: memory,
        ..Setup::default()
    };
    Some(setup.counted())
}

// ── Modrinth App ──

/// Its instances are in a database. It's read from a copy, so the app can have it open and
/// nothing beside it changes.
fn modrinth(folder: &Path) -> Vec<Setup> {
    let copy = std::env::temp_dir().join(format!("wisp-modrinth-{}-{:x}", std::process::id(), rand_name()));
    let rows = (|| {
        std::fs::create_dir_all(&copy).ok()?;
        std::fs::copy(folder.join("app.db"), copy.join("app.db")).ok()?;
        // What it hasn't written into the database itself yet.
        let _ = std::fs::copy(folder.join("app.db-wal"), copy.join("app.db-wal"));
        modrinth_rows(&copy.join("app.db")).ok()
    })();
    let _ = std::fs::remove_dir_all(&copy);
    let Some((root, rows)) = rows else { return Vec::new() };
    let profiles = root.map_or_else(|| folder.to_path_buf(), PathBuf::from).join("profiles");
    rows.into_iter()
        .filter_map(|row| {
            let game_dir = profiles.join(&row.path);
            let kind = loader(&row.loader).unwrap_or_default();
            // Seconds in its tables.
            let last_played = row.last_played.map(|at| if at < 100_000_000_000 { at * 1000 } else { at });
            let icon = row.icon.and_then(|icon| super::icon::picture(&folder.join(icon)));
            let setup = Setup { id: text(&game_dir), name: row.name, game_version: Some(row.game_version), loader: kind, loader_version: row.loader_version.filter(|_| kind != Loader::Vanilla), icon, last_played, ..Setup::default() };
            game_dir.is_dir().then(|| Setup { game_dir, ..setup }.counted())
        })
        .collect()
}

fn rand_name() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|now| now.as_nanos()).unwrap_or_default()
}

struct Row {
    path: String,
    name: String,
    icon: Option<String>,
    game_version: String,
    loader: String,
    loader_version: Option<String>,
    last_played: Option<i64>,
}

fn modrinth_rows(database: &Path) -> rusqlite::Result<(Option<String>, Vec<Row>)> {
    let database = rusqlite::Connection::open(database)?;
    let root = database.query_row("SELECT custom_dir FROM settings LIMIT 1", [], |row| row.get::<_, Option<String>>(0)).ok().flatten().filter(|dir| !dir.is_empty());
    // Since June 2026 an instance and what's in it are two tables; before, one.
    let now = "SELECT i.path, i.name, i.icon_path, c.game_version, c.loader, c.loader_version, i.last_played FROM instances i JOIN instance_content_sets c ON c.id = i.applied_content_set_id";
    let before = "SELECT path, name, icon_path, game_version, mod_loader, mod_loader_version, last_played FROM profiles";
    let mut asked = database.prepare(now).or_else(|_| database.prepare(before))?;
    let rows = asked.query_map([], |row| {
        Ok(Row { path: row.get(0)?, name: row.get(1)?, icon: row.get(2)?, game_version: row.get(3)?, loader: row.get(4)?, loader_version: row.get(5)?, last_played: row.get(6)? })
    })?;
    Ok((root, rows.filter_map(Result::ok).collect()))
}

// ── CurseForge, ATLauncher, GDLauncher, FTB App ──

fn curseforge(folder: &Path) -> Option<Setup> {
    let file = json(&folder.join("minecraftinstance.json"))?;
    let base = &file["baseModLoader"];
    let (_, loader, loader_version) = string(&base["name"]).map(|name| version_name(&name)).unwrap_or_default();
    let game_version = string(&base["minecraftVersion"]).or_else(|| string(&file["gameVersion"]));
    let setup = Setup {
        id: text(folder),
        name: string(&file["name"]).unwrap_or_else(|| named(folder)),
        game_version,
        loader,
        loader_version,
        game_dir: folder.to_path_buf(),
        last_played: file["lastPlayed"].as_str().and_then(moment),
        memory_mb: (file["isMemoryOverride"].as_bool() == Some(true)).then(|| file["allocatedMemory"].as_u64()?.try_into().ok()).flatten(),
        ..Setup::default()
    };
    Some(setup.counted())
}

fn atlauncher(folder: &Path) -> Option<Setup> {
    let file = json(&folder.join("instance.json"))?;
    let about = file.get("launcher").filter(|about| about.is_object())?;
    let mods = &about["loaderVersion"];
    let kind = mods["type"].as_str().and_then(loader).unwrap_or_default();
    let setup = Setup {
        id: text(folder),
        name: string(&about["name"]).unwrap_or_else(|| named(folder)),
        game_version: string(&file["id"]),
        loader: kind,
        loader_version: string(&mods["version"]).filter(|_| kind != Loader::Vanilla),
        icon: super::icon::picture(&folder.join("instance.png")),
        game_dir: folder.to_path_buf(),
        last_played: file["lastPlayed"].as_i64().or_else(|| file["lastPlayed"].as_str().and_then(moment)),
        memory_mb: about["maximumMemory"].as_u64().and_then(|memory| memory.try_into().ok()),
        ..Setup::default()
    };
    Some(setup.counted())
}

fn gdlauncher(folder: &Path) -> Option<Setup> {
    let file = json(&folder.join("instance.json"))?;
    let game = file.get("game_configuration")?;
    let version = &game["version"];
    let mods = version["modloaders"].as_array().and_then(|list| list.first()).cloned().unwrap_or_default();
    let kind = mods["type"].as_str().and_then(loader).unwrap_or_default();
    let setup = Setup {
        id: text(folder),
        name: string(&file["name"]).unwrap_or_else(|| named(folder)),
        game_version: string(&version["release"]),
        loader: kind,
        loader_version: string(&mods["version"]).filter(|_| kind != Loader::Vanilla).map(|build| without_game(&build, version["release"].as_str())),
        icon: file["icon"].as_str().filter(|icon| !icon.contains("..")).and_then(|icon| super::icon::picture(&folder.join(icon))),
        game_dir: folder.join("instance"),
        last_played: file["last_played"].as_str().and_then(moment),
        memory_mb: game["memory"]["max_mb"].as_u64().and_then(|memory| memory.try_into().ok()),
        ..Setup::default()
    };
    Some(setup.counted())
}

/// "1.20.1-47.2.0" as "47.2.0".
fn without_game(build: &str, game: Option<&str>) -> String {
    game.and_then(|game| build.strip_prefix(game)?.strip_prefix('-')).unwrap_or(build).to_string()
}

fn ftb(folder: &Path) -> Option<Setup> {
    let file = json(&folder.join("instance.json"))?;
    let game_version = string(file.get("mcVersion")?);
    let (_, loader, build) = string(&file["modLoader"]).map(|name| version_name(&name)).unwrap_or_default();
    let setup = Setup {
        id: text(folder),
        name: string(&file["name"]).unwrap_or_else(|| named(folder)),
        loader_version: build.map(|build| without_game(&build, game_version.as_deref())).filter(|_| loader != Loader::Vanilla),
        game_version,
        loader,
        icon: super::icon::picture(&folder.join("folder.jpg")),
        game_dir: folder.to_path_buf(),
        last_played: file["lastPlayed"].as_i64().map(|at| if at < 100_000_000_000 { at * 1000 } else { at }),
        memory_mb: file["memory"].as_u64().filter(|memory| *memory > 0).and_then(|memory| memory.try_into().ok()),
        ..Setup::default()
    };
    Some(setup.counted())
}
