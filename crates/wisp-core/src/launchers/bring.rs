//! Copies what the player chose from another launcher's instance into a new one of Wisp's.

use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Setup;
use crate::instances::{GAME_DIR, Instance, InstanceError, InstanceStore, NewInstance};
use crate::{disk, worlds};

/// Beside the instance's own file: where it came from, so it isn't brought over twice by accident.
const ORIGIN: &str = "came-from.json";

/// What to bring from one instance of another launcher.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wish {
    /// The setup's id.
    pub setup: String,
    /// Another name than the one it has.
    #[serde(default)]
    pub name: Option<String>,
    /// Folders of the worlds to bring; None: all.
    #[serde(default)]
    pub worlds: Option<Vec<String>>,
    /// Mods and everything they keep.
    pub mods: bool,
    /// Resource packs and shaders.
    pub packs: bool,
    pub screenshots: bool,
    /// options.txt.
    pub settings: bool,
    pub servers: bool,
}

/// How far it is, for a progress bar.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub done_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Brought {
    pub instance: Instance,
    pub worlds: usize,
    /// Worlds that stayed behind, and why, a sentence each.
    pub skipped: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Origin {
    setup: String,
    at: i64,
}

/// Folders and files at the top of a game folder that belong to a launcher or the game itself, or
/// are chosen on their own.
fn stays_behind(name: &str) -> bool {
    const OTHERS: [&str; 34] = [
        "saves", "resourcepacks", "texturepacks", "shaderpacks", "screenshots", "options.txt", "servers.dat", "servers.dat_old", "logs", "crash-reports", "versions", "libraries", "assets", "runtime", "bin", "natives", "webcache2", "webcache", "downloads", "server-resource-packs", "launcher_profiles.json",
        "launcher_accounts.json", "instance.json", "minecraftinstance.json", "manifest.json", "modlist.html", "profile.json", "launcher_settings.json", "usercache.json", "usernamecache.json", "disabledmods", "profileimage", "sklauncher", "backups",
    ];
    let lower = name.to_lowercase();
    // Accounts and sign-ins never come along, whatever the launcher calls them.
    OTHERS.contains(&lower.as_str()) || ["launcher_", "tlauncher", "sklauncher", "hs_err_pid", "instance."].iter().any(|start| lower.starts_with(start)) || lower.starts_with('.') || ["account", "token", "credential"].iter().any(|word| lower.contains(word)) || lower.ends_with(".log")
}

/// Every file to copy, by where it goes in the new game folder.
fn files(setup: &Setup, wish: &Wish) -> Vec<(PathBuf, PathBuf, u64)> {
    let mut found = Vec::new();
    let mut take = |name: &str| walk(&setup.game_dir.join(name), &PathBuf::from(name), 0, &mut found);
    if wish.mods {
        for entry in std::fs::read_dir(&setup.game_dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !stays_behind(&name) {
                take(&name);
            }
        }
    }
    for (wanted, name) in [(wish.packs, "resourcepacks"), (wish.packs, "shaderpacks"), (wish.screenshots, "screenshots"), (wish.settings, "options.txt"), (wish.servers, "servers.dat")] {
        if wanted {
            take(name);
        }
    }
    found
}

fn walk(from: &Path, to: &Path, depth: usize, found: &mut Vec<(PathBuf, PathBuf, u64)>) {
    // A folder at the top may be a link to one elsewhere; further in, links are left alone.
    let Ok(meta) = (if depth == 0 { std::fs::metadata(from) } else { std::fs::symlink_metadata(from) }) else { return };
    if meta.is_file() {
        found.push((from.to_path_buf(), to.to_path_buf(), meta.len()));
    } else if meta.is_dir() && depth < 64 {
        for entry in std::fs::read_dir(from).into_iter().flatten().flatten() {
            walk(&entry.path(), &to.join(entry.file_name()), depth + 1, found);
        }
    }
}

/// How much there is of each part of a setup, in bytes.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sizes {
    /// By the world's folder.
    pub worlds: std::collections::BTreeMap<String, u64>,
    pub mods: u64,
    pub packs: u64,
    pub screenshots: u64,
}

pub fn measure(setup: &Setup) -> Sizes {
    let none = Wish { setup: setup.id.clone(), name: None, worlds: None, mods: false, packs: false, screenshots: false, settings: false, servers: false };
    let size = |wish: Wish| files(setup, &wish).iter().map(|(_, _, size)| size).sum();
    Sizes {
        worlds: setup.worlds.iter().filter_map(|world| Some((world.folder.clone(), crate::storage::dir_size(&worlds::world_dir(&setup.game_dir, &world.folder)?)))).collect(),
        mods: size(Wish { mods: true, ..none.clone() }),
        packs: size(Wish { packs: true, ..none.clone() }),
        screenshots: size(Wish { screenshots: true, ..none }),
    }
}

impl Sizes {
    /// How much of it a wish brings.
    fn of(&self, wish: &Wish) -> u64 {
        let worlds = self.worlds.iter().filter(|(folder, _)| wish.worlds.as_ref().is_none_or(|wanted| wanted.contains(folder))).map(|(_, size)| size).sum::<u64>();
        worlds + if wish.mods { self.mods } else { 0 } + if wish.packs { self.packs } else { 0 } + if wish.screenshots { self.screenshots } else { 0 }
    }
}

/// Room to leave on the disk, so the computer doesn't stall.
const SPARE: u64 = 1 << 30;

/// Whether everything chosen fits, before any of it is copied: Err says how much is missing.
pub fn room_for(store: &InstanceStore, chosen: &[(Setup, Wish)]) -> Result<(), String> {
    // A Mac's disk keeps one copy of files that are the same, so copies on it take no room.
    #[cfg(target_os = "macos")]
    let chosen: Vec<_> = {
        use std::os::unix::fs::MetadataExt;
        let disk = |path: &Path| path.ancestors().find_map(|path| std::fs::metadata(path).ok()).map(|meta| meta.dev());
        let ours = disk(store.root());
        chosen.iter().filter(|(setup, _)| disk(&setup.game_dir) != ours).collect()
    };
    let needed = chosen.iter().map(|(setup, wish)| measure(setup).of(wish)).sum::<u64>();
    match crate::device::free_space(store.root()) {
        Some(free) if needed > 0 && free < needed + SPARE => {
            let gb = |bytes: u64| bytes as f64 / 1e9;
            Err(format!("That's {:.1} GB, and this disk has {:.1} GB free. Bring over less, or make some room first.", gb(needed), gb(free)))
        }
        _ => Ok(()),
    }
}

/// Makes an instance of `setup` with what `wish` says, once all of it is copied: one that stops
/// halfway leaves nothing (`step` answering with an error stops it). The version and loader are the ones it's to have in Wisp.
pub fn bring_over(store: &InstanceStore, setup: &Setup, wish: &Wish, game_version: String, loader_version: Option<String>, now_ms: i64, step: &dyn Fn(Step) -> std::io::Result<()>) -> Result<Brought, InstanceError> {
    disk::create_dir_all(store.root())?;
    let waiting = crate::swap::Waiting::new(store.root(), &format!("from-{:x}", BuildHasherDefault::<DefaultHasher>::default().hash_one(&setup.id)))?;
    let game = waiting.path().join(GAME_DIR);
    disk::create_dir_all(&game)?;

    let files = files(setup, wish);
    let chosen: Vec<_> = setup.worlds.iter().filter(|world| wish.worlds.as_ref().is_none_or(|wanted| wanted.contains(&world.folder))).filter_map(|world| Some((world, worlds::world_dir(&setup.game_dir, &world.folder)?))).collect();
    let sizes: Vec<u64> = chosen.iter().map(|(_, dir)| crate::storage::dir_size(dir)).collect();
    let total_bytes = files.iter().map(|(_, _, size)| size).sum::<u64>() + sizes.iter().sum::<u64>();
    let mut done_bytes = 0;
    step(Step { done_bytes, total_bytes })?;

    let mut made: Option<PathBuf> = None;
    for (from, to, size) in &files {
        let target = game.join(to);
        if let Some(parent) = target.parent().filter(|parent| made.as_deref() != Some(*parent)) {
            disk::create_dir_all(parent)?;
            made = Some(parent.to_path_buf());
        }
        match disk::copy(from, &target) {
            Ok(_) => {}
            // Gone since it was listed: a log, or something a running game keeps.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && !from.exists() => {}
            Err(error) => return Err(error.into()),
        }
        done_bytes += size;
        step(Step { done_bytes, total_bytes })?;
    }

    let (mut brought, mut skipped) = (0, Vec::new());
    for ((world, dir), size) in chosen.iter().zip(&sizes) {
        if worlds::is_open(dir) {
            skipped.push(format!("{} is open in Minecraft. Close it, then bring it over.", world.name));
        } else {
            match worlds::import_folder(dir, &game, &world.folder) {
                Ok(_) => brought += 1,
                Err(error) if disk::is_full(&error) => return Err(error.into()),
                Err(error) => skipped.push(format!("{} couldn't be copied: {error}", world.name)),
            }
        }
        done_bytes += size;
        step(Step { done_bytes, total_bytes })?;
    }
    // Where worlds waited while they were copied.
    let _ = std::fs::remove_dir(game.join(worlds::SAVES).join(".wisp-swap"));

    let name = wish.name.as_deref().map(str::trim).filter(|name| !name.is_empty()).unwrap_or(&setup.name).to_string();
    let icon = setup.icon.clone().filter(|icon| icon.len() < 200_000);
    let instance = store.create(NewInstance { name, game_version, loader: setup.loader, loader_version: loader_version.clone(), icon }, loader_version, now_ms)?;
    let put = || -> std::io::Result<Instance> {
        let dir = store.root().join(&instance.id);
        std::fs::remove_dir(dir.join(GAME_DIR))?;
        disk::rename(&game, &dir.join(GAME_DIR))?;
        disk::write(&dir.join(ORIGIN), &serde_json::to_vec(&Origin { setup: setup.id.clone(), at: now_ms })?)?;
        disk::sync_dir(&dir)?;
        Ok(instance.clone())
    };
    match put() {
        Ok(mut instance) => {
            if let Some(at) = setup.last_played {
                let _ = store.mark_played(&instance.id, at);
                instance.last_played = Some(at);
            }
            Ok(Brought { instance, worlds: brought, skipped })
        }
        Err(error) => {
            let _ = store.delete(&instance.id);
            Err(error.into())
        }
    }
}

/// The setups that are in Wisp already, with the instance each became.
pub fn already(store: &InstanceStore) -> std::collections::HashMap<String, String> {
    store
        .list()
        .into_iter()
        .filter_map(|instance| {
            let origin: Origin = serde_json::from_slice(&std::fs::read(store.root().join(&instance.id).join(ORIGIN)).ok()?).ok()?;
            Some((origin.setup, instance.id))
        })
        .collect()
}
