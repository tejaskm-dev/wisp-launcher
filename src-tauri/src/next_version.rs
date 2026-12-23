//! Keeps an eye on the mods of instances that aren't on the newest Minecraft: turns mods a move
//! had to turn off back on once their build is out, and says when everything has a build for the
//! next version (see `wisp_core::next_version`). A few times a day, never for an instance that's
//! being played.

use std::time::Duration;

use tauri::{AppHandle, Manager, State};
use wisp_core::applog::Category as LogCategory;
use wisp_core::instances::Instance;
use wisp_core::next_version::{self, Readiness};
use wisp_core::notifications::{Category, Notification, Target};
use wisp_core::{curseforge, versions};

use crate::instance_page::{instance_and_dir, named_items, scanned};
use crate::library::{self, busy};
use crate::{Launches, Network, Paths, SettingsState, current_settings, notifications, now_ms};

const AFTER_OPENING: Duration = Duration::from_secs(90);
const BETWEEN_LOOKS: Duration = Duration::from_secs(6 * 60 * 60);
/// Opening an instance's page looks again when the last look is older than this.
const FRESH_MS: i64 = 30 * 60 * 1000;
/// Instances nobody has played for this long aren't worth telling about.
const PLAYED_WITHIN_MS: i64 = 60 * 24 * 60 * 60 * 1000;

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(AFTER_OPENING).await;
        loop {
            let instances = app.state::<Paths>().instances().list();
            for instance in instances.into_iter().filter(|instance| now_ms() - instance.last_played.unwrap_or(instance.created) < PLAYED_WITHIN_MS) {
                if busy(&app.state::<Launches>(), &instance.id) {
                    continue;
                }
                if let Err(error) = look_at(&app, &instance, true).await {
                    crate::logs::noise(LogCategory::Updates, "next_version", &format!("Couldn't look at the mods of {}: {error}", instance.name));
                }
            }
            tokio::time::sleep(BETWEEN_LOOKS).await;
        }
    });
}

/// Turns waiting mods back on, then counts what has a build for the newest version. `tell` says
/// so in a notification, once per version.
async fn look_at(app: &AppHandle, instance: &Instance, tell: bool) -> Result<Option<Readiness>, String> {
    let (paths, network) = (app.state::<Paths>(), app.state::<Network>());
    let (instance, dir) = instance_and_dir(&paths, &instance.id)?;
    if instance.resting.is_some() {
        return Ok(None);
    }
    if !next_version::waiting(&dir).is_empty() && !busy(&app.state::<Launches>(), &instance.id) {
        let back = turn_back_on(app, &instance, &dir).await?;
        if !back.is_empty() {
            let now = now_ms();
            let title = if let [one] = back.as_slice() { format!("{one} is back on in {}", instance.name) } else { format!("{} mods are back on in {}", back.len(), instance.name) };
            let body = if back.len() == 1 { format!("Its build for {} is out.", instance.game_version) } else { format!("{}: their builds for {} are out.", back.join(", "), instance.game_version) };
            notifications::push(app, Notification::new(format!("back-on:{}:{now}", instance.id), Category::System, title, now).body(body).target(Target::Instance { instance_id: instance.id.clone() }), false);
        }
    }
    let newest = network.versions.get_or_fetch(versions::game_versions(&network.client)).await?.latest_release;
    if !next_version::worth_watching(&instance, &newest) {
        return Ok(None);
    }
    let scan = scanned(&network, &dir).await?;
    let items = named_items(&paths, &instance, &dir, &scan);
    let Some(mut readiness) = next_version::look(&network.client, &instance, &dir, &scan, &items, &newest, now_ms()).await.map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    if tell && readiness.all_ready() && !readiness.told {
        readiness.told = true;
        next_version::keep(&dir, &readiness);
        let now = now_ms();
        let mods = if readiness.total == 1 { "Its mod has".to_string() } else { format!("All {} mods have", readiness.total) };
        let notification = Notification::new(format!("next-version:{}:{newest}", instance.id), Category::System, format!("{} can move to Minecraft {newest}", instance.name), now)
            .body(format!("{mods} a build for it now."))
            .target(Target::Instance { instance_id: instance.id.clone() });
        notifications::push(app, notification, false);
    }
    Ok(Some(readiness))
}

/// Turns on the mods a move had to turn off that have a build for the version it's on now.
pub async fn turn_back_on(app: &AppHandle, instance: &Instance, dir: &std::path::Path) -> Result<Vec<String>, String> {
    if next_version::waiting(dir).is_empty() {
        return Ok(Vec::new());
    }
    let network = app.state::<Network>();
    let settings = current_settings(&app.state::<SettingsState>());
    let key = curseforge::api_key(&settings.curseforge_api_key);
    let scan = scanned(&network, dir).await?;
    let back = next_version::bring_back(&network.downloads, instance, dir, &scan, settings.concurrent_downloads as usize, key.as_deref(), now_ms()).await.map_err(|error| error.to_string())?;
    if !back.is_empty() {
        crate::logs::info(LogCategory::Updates, "next_version", &format!("Turned back on in {}: {}", instance.name, back.join(", ")));
        library::journal_changed(app);
    }
    Ok(back)
}

/// How many of an instance's mods have a build for the newest Minecraft; null when it's on it
/// already, or there's nothing to count.
#[tauri::command]
pub async fn get_next_version(id: String, app: AppHandle, paths: State<'_, Paths>, network: State<'_, Network>) -> Result<Option<Readiness>, String> {
    let (instance, dir) = instance_and_dir(&paths, &id)?;
    let newest = network.versions.get_or_fetch(versions::game_versions(&network.client)).await?.latest_release;
    if !next_version::worth_watching(&instance, &newest) {
        return Ok(None);
    }
    // Looked a moment ago, and no mods came or went since.
    if let Some(last) = next_version::last_look(&dir)
        && last.game_version == newest
        && now_ms() - last.checked < FRESH_MS
        && !changed_since(&dir, last.checked)
    {
        return Ok(Some(last));
    }
    look_at(&app, &instance, false).await
}

/// Whether the mods folder changed after a moment.
fn changed_since(dir: &std::path::Path, at: i64) -> bool {
    std::fs::metadata(dir.join(wisp_core::instances::GAME_DIR).join("mods"))
        .and_then(|folder| folder.modified())
        .ok()
        .and_then(|changed| changed.duration_since(std::time::UNIX_EPOCH).ok())
        .is_some_and(|changed| changed.as_millis() as i64 > at)
}
