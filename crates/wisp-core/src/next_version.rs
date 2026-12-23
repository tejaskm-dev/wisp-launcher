//! Waiting for mods to catch up with Minecraft: how many of an instance's mods have a build for
//! the newest version, and the mods a move turned off for having none, which come back on when
//! theirs is out. A build existing is all Modrinth can say; whether it works is for playing to
//! show, so nothing here says "works".

use std::cmp::Ordering;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::content;
use crate::http::HttpClient;
use crate::instances::{Instance, Loader};
use crate::inventory::{self, DISABLED, InventoryError, Item, Scan};
use crate::loaders;
use crate::modrinth::{self, ProjectType};

/// The mods a move turned off, in the instance's folder.
const WAITING: &str = "waiting.json";
/// The last look, in the instance's folder.
const LAST_LOOK: &str = "next-version.json";

/// A mod turned off by a move because it had no build yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    /// Its path in the game folder while it's on.
    pub file: String,
    pub name: String,
}

/// How far an instance's mods are with the newest Minecraft version.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Readiness {
    pub game_version: String,
    /// The mod loader runs on it.
    pub loader_ready: bool,
    /// Mods with a build for it, out of the turned-on ones Modrinth knows.
    pub ready: u32,
    pub total: u32,
    /// The ones without.
    pub without: Vec<String>,
    /// Mods Modrinth doesn't have, so there's no telling.
    pub unknown: Vec<String>,
    /// Unix milliseconds.
    pub checked: i64,
    /// The player was told everything has a build.
    pub told: bool,
}

impl Readiness {
    pub fn all_ready(&self) -> bool {
        self.loader_ready && self.total > 0 && self.ready == self.total
    }
}

/// Remembers mods a move turned off (their paths while on).
pub fn remember(instance_dir: &Path, turned_off: &[Waiting]) {
    if turned_off.is_empty() {
        return;
    }
    let mut all = waiting(instance_dir);
    all.retain(|kept| !turned_off.iter().any(|new| new.file == kept.file));
    all.extend(turned_off.iter().cloned());
    save(instance_dir, &all);
}

fn save(instance_dir: &Path, waiting: &[Waiting]) {
    let path = instance_dir.join(WAITING);
    if waiting.is_empty() {
        let _ = std::fs::remove_file(path);
    } else if let Ok(bytes) = serde_json::to_vec(waiting) {
        let _ = std::fs::write(path, bytes);
    }
}

/// The mods still turned off by a move: one that was turned on or taken out since isn't waiting.
pub fn waiting(instance_dir: &Path) -> Vec<Waiting> {
    let all: Vec<Waiting> = std::fs::read(instance_dir.join(WAITING)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    all.into_iter()
        .filter(|item| content::safe_join(&instance_dir.join(crate::instances::GAME_DIR), &format!("{}{DISABLED}", item.file)).is_some_and(|path| path.is_file()))
        .collect()
}

/// Turns the waiting mods that have a build for the instance's version back on, with that build.
/// Returns their names. `scan` must have been identified.
pub async fn bring_back(client: &HttpClient, instance: &Instance, instance_dir: &Path, scan: &Scan, concurrency: usize, curseforge_key: Option<&str>, now: i64) -> Result<Vec<String>, InventoryError> {
    let mut waiting = waiting(instance_dir);
    let Some(loaders) = content::compatible_loaders(instance.loader, ProjectType::Mod) else {
        return Ok(Vec::new());
    };
    let off = |item: &Waiting| format!("{}{DISABLED}", item.file);
    // Another copy that's on (put in by hand meanwhile) settles it.
    waiting.retain(|item| scan.build_of(&off(item)).is_none_or(|build| !scan.has_on(&build.project_id)));
    let hashes: Vec<String> = waiting.iter().filter_map(|item| scan.build_of(&off(item))).map(|build| build.sha1).collect();
    let latest = modrinth::latest_by_hashes(client, &hashes, &loaders, &[&instance.game_version]).await?;
    let mut back = Vec::new();
    let mut still = Vec::new();
    for item in waiting {
        let file = off(&item);
        let Some((build, version)) = scan.build_of(&file).and_then(|build| latest.get(&build.sha1).map(|version| (build, version))) else {
            still.push(item);
            continue;
        };
        let done = if version.id == build.version_id {
            inventory::set_enabled(instance_dir, &file, true).is_ok()
        } else {
            match inventory::install_version(client, instance, instance_dir, &file, &version.id, concurrency, curseforge_key, now).await {
                Ok(installed) => installed.iter().find(|item| item.project_id == version.project_id).is_some_and(|main| inventory::set_enabled(instance_dir, &on_disk(instance_dir, &main.file), true).is_ok()),
                Err(_) => false,
            }
        };
        if done { back.push(item.name) } else { still.push(item) }
    }
    save(instance_dir, &still);
    Ok(back)
}

/// Where a file is now: `install_version` leaves the new build of a turned-off mod off.
fn on_disk(instance_dir: &Path, file: &str) -> String {
    let base = file.strip_suffix(DISABLED).unwrap_or(file);
    let off = format!("{base}{DISABLED}");
    if instance_dir.join(crate::instances::GAME_DIR).join(&off).is_file() { off } else { base.to_string() }
}

/// Whether an instance is worth watching: its own mods (a modpack's come with the pack's own
/// updates), and a Minecraft version that isn't the newest.
pub fn worth_watching(instance: &Instance, newest: &str) -> bool {
    instance.loader != Loader::Vanilla && instance.modpack.is_none() && instance.resting.is_none() && loaders::compare_versions(newest, &instance.game_version) == Ordering::Greater
}

/// Counts the mods with a build for `newest`. None when there's nothing to count. `items` are the
/// scan's.
pub async fn look(client: &HttpClient, instance: &Instance, instance_dir: &Path, scan: &Scan, items: &[Item], newest: &str, now: i64) -> Result<Option<Readiness>, InventoryError> {
    let plan = scan.plan_move(client, items, newest, instance.loader).await?;
    let ready = (plan.updates.len() + plan.unchanged.len()) as u32;
    let total = ready + plan.without_build.len() as u32;
    if total == 0 {
        let _ = std::fs::remove_file(instance_dir.join(LAST_LOOK));
        return Ok(None);
    }
    let names = |items: Vec<inventory::MoveItem>| items.into_iter().map(|item| item.name).collect();
    let readiness = Readiness {
        game_version: newest.to_string(),
        loader_ready: loaders::recommended(client, instance.loader, newest).await?.is_some(),
        ready,
        total,
        without: names(plan.without_build),
        unknown: names(plan.unknown),
        checked: now,
        told: last_look(instance_dir).is_some_and(|last| last.game_version == newest && last.told),
    };
    keep(instance_dir, &readiness);
    Ok(Some(readiness))
}

/// The last look at an instance, if there was one.
pub fn last_look(instance_dir: &Path) -> Option<Readiness> {
    serde_json::from_slice(&std::fs::read(instance_dir.join(LAST_LOOK)).ok()?).ok()
}

pub fn keep(instance_dir: &Path, readiness: &Readiness) {
    if let Ok(bytes) = serde_json::to_vec(readiness) {
        let _ = std::fs::write(instance_dir.join(LAST_LOOK), bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_mods_a_move_turned_off_and_nobody_touched_since_are_waiting() {
        let dir = std::env::temp_dir().join(format!("wisp-waiting-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mods = dir.join("minecraft/mods");
        std::fs::create_dir_all(&mods).unwrap();
        for name in ["a.jar.disabled", "b.jar.disabled"] {
            std::fs::write(mods.join(name), name).unwrap();
        }
        let item = |name: &str| Waiting { file: format!("mods/{name}.jar"), name: name.to_uppercase() };
        remember(&dir, &[item("a")]);
        remember(&dir, &[item("a"), item("b"), item("gone")]);
        assert_eq!(waiting(&dir), [item("a"), item("b")]);
        std::fs::rename(mods.join("a.jar.disabled"), mods.join("a.jar")).unwrap();
        assert_eq!(waiting(&dir), [item("b")]);
        std::fs::write(dir.join(WAITING), r#"[{"file":"../../elsewhere","name":"x"}]"#).unwrap();
        assert!(waiting(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn everything_ready_needs_the_loader_too() {
        let mut readiness = Readiness { ready: 3, total: 3, loader_ready: true, ..Readiness::default() };
        assert!(readiness.all_ready());
        readiness.loader_ready = false;
        assert!(!readiness.all_ready());
        readiness = Readiness { loader_ready: true, ..Readiness::default() };
        assert!(!readiness.all_ready());
    }
}
