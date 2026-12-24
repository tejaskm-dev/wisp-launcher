//! Bringing instances over from other launchers on this computer: finding them, what's chosen of
//! each, and copying it while saying how far it is.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use wisp_core::instances::{Instance, Loader};
use wisp_core::journal::Event;
use wisp_core::launchers::{self, Launcher, Places, Setup, Sizes, Wish};
use wisp_core::{loaders, versions};

use crate::library::{self, blocking};
use crate::{Network, Paths, instance_label, now_ms};

/// Sent while something is being brought over.
const EVENT: &str = "launcher-import";

/// What was found last. What's brought over is looked up in it: the window only names it.
#[derive(Default)]
pub struct Launchers {
    found: Mutex<Vec<Launcher>>,
    stop: AtomicBool,
    busy: tokio::sync::Mutex<()>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    launchers: Vec<Launcher>,
    /// Setups that are in Wisp already, with the instance each became.
    already: HashMap<String, String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    setup: String,
    /// Which one it is, from 0, and how many there are.
    index: usize,
    count: usize,
    done_bytes: u64,
    total_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    setup: String,
    instance: Option<Instance>,
    worlds: usize,
    /// What stayed behind, or why nothing came, a sentence each.
    problems: Vec<String>,
}

fn lock(launchers: &Mutex<Vec<Launcher>>) -> std::sync::MutexGuard<'_, Vec<Launcher>> {
    launchers.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[tauri::command]
pub async fn find_launchers(state: State<'_, Launchers>, paths: State<'_, Paths>) -> Result<Found, String> {
    let store = paths.instances();
    let (launchers, already) = blocking(move || Ok((Places::here().map(|places| launchers::find(&places)).unwrap_or_default(), launchers::already(&store)))).await?;
    let mut found = lock(&state.found);
    // Folders picked before stay.
    let picked: Vec<Launcher> = found.drain(..).filter(|launcher| launcher.kind == launchers::Kind::Folder).collect();
    *found = launchers.into_iter().chain(picked).collect();
    Ok(Found { launchers: found.clone(), already })
}

/// Looks in a folder the player picks. None: they closed the picker.
#[tauri::command]
pub async fn pick_launcher_folder(app: AppHandle, state: State<'_, Launchers>) -> Result<Option<Launcher>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title("Choose a launcher's folder, an instance, or a game folder").blocking_pick_folder()).await.map_err(|error| error.to_string())?;
    let Some(folder) = picked.and_then(|folder| folder.into_path().ok()) else { return Ok(None) };
    let launcher = blocking(move || launchers::look_in(&folder).ok_or_else(|| "There are no Minecraft worlds or mods in that folder. Pick the launcher's own folder, or the one with \"saves\" in it.".to_string())).await?;
    let mut found = lock(&state.found);
    found.retain(|known| known.id != launcher.id);
    found.push(launcher.clone());
    Ok(Some(launcher))
}

/// How much there is of everything found, by setup. Looked up after the list, which it can lag
/// behind by a few seconds.
#[tauri::command]
pub async fn measure_launchers(state: State<'_, Launchers>) -> Result<HashMap<String, Sizes>, String> {
    let setups: Vec<Setup> = lock(&state.found).iter().flat_map(|launcher| launcher.setups.clone()).collect();
    blocking(move || Ok(setups.iter().map(|setup| (setup.id.clone(), launchers::measure(setup))).collect())).await
}

#[tauri::command]
pub fn stop_launcher_import(state: State<'_, Launchers>) {
    state.stop.store(true, Ordering::Relaxed);
}

/// Brings over what was chosen, one instance at a time. One that can't come doesn't hold up the
/// rest.
#[tauri::command]
pub async fn import_from_launchers(wishes: Vec<Wish>, app: AppHandle, state: State<'_, Launchers>) -> Result<Vec<Outcome>, String> {
    let _one = state.busy.try_lock().map_err(|_| "Wisp is still bringing things over.".to_string())?;
    state.stop.store(false, Ordering::Relaxed);
    let count = wishes.len();
    let store = app.state::<Paths>().instances();
    let chosen: Vec<(Setup, Wish)> = {
        let found = lock(&state.found);
        wishes.iter().filter_map(|wish| Some((found.iter().flat_map(|launcher| &launcher.setups).find(|setup| setup.id == wish.setup)?.clone(), wish.clone()))).collect()
    };
    blocking(move || launchers::room_for(&store, &chosen)).await?;
    let mut outcomes = Vec::new();
    for (index, wish) in wishes.into_iter().enumerate() {
        if state.stop.load(Ordering::Relaxed) {
            break;
        }
        let setup = lock(&state.found).iter().flat_map(|launcher| &launcher.setups).find(|setup| setup.id == wish.setup).cloned();
        let id = wish.setup.clone();
        let outcome = match setup {
            None => Err("It isn't there anymore.".to_string()),
            Some(setup) => bring(&app, setup, wish, index, count).await,
        };
        let stopped = state.stop.load(Ordering::Relaxed);
        outcomes.push(match outcome {
            Ok(outcome) => outcome,
            Err(_) if stopped => break,
            Err(problem) => Outcome { setup: id, instance: None, worlds: 0, problems: vec![problem] },
        });
    }
    Ok(outcomes)
}

async fn bring(app: &AppHandle, setup: Setup, wish: Wish, index: usize, count: usize) -> Result<Outcome, String> {
    let client = app.state::<Network>().client.clone();
    let game_version = match setup.game_version.clone() {
        Some(version) => version,
        // "Latest release", or a folder that doesn't say.
        None => versions::game_versions(&client).await.map_err(|error| format!("Couldn't tell which Minecraft version it needs: {error}"))?.latest_release,
    };
    let loader_version = match (setup.loader, setup.loader_version.clone()) {
        (Loader::Vanilla, _) => None,
        (_, Some(version)) => Some(version),
        (loader, None) => Some(loaders::recommended(&client, loader, &game_version).await.map_err(|error| error.to_string())?.ok_or_else(|| format!("{} doesn't support Minecraft {game_version} yet.", loader.display_name()))?),
    };
    let store = app.state::<Paths>().instances();
    let told = app.clone();
    let id = setup.id.clone();
    let brought = blocking(move || {
        let told_at = std::cell::Cell::new(None::<std::time::Instant>);
        let step = |step: launchers::Step| {
            if told.state::<Launchers>().stop.load(Ordering::Relaxed) {
                return Err(std::io::Error::other("stopped"));
            }
            // Thousands of small files: ten times a second is plenty.
            if step.done_bytes == step.total_bytes || told_at.get().is_none_or(|at| at.elapsed().as_millis() >= 100) {
                told_at.set(Some(std::time::Instant::now()));
                let _ = told.emit(EVENT, Progress { setup: wish.setup.clone(), index, count, done_bytes: step.done_bytes, total_bytes: step.total_bytes });
            }
            Ok(())
        };
        let mut brought = launchers::bring_over(&store, &setup, &wish, game_version, loader_version, now_ms(), &step).map_err(|error| error.to_string())?;
        if let Some(memory) = setup.memory_mb.filter(|memory| wish.settings && (1024..=65_536).contains(memory))
            && let Ok(changed) = store.update(&brought.instance.id, |instance| instance.memory_mb = Some(memory))
        {
            brought.instance = changed;
        }
        Ok(brought)
    })
    .await?;
    let instance = brought.instance;
    library::note_event(app, Some(&instance.id), None, Event::InstanceCreated { name: instance.name.clone(), label: instance_label(&instance) });
    Ok(Outcome { setup: id, worlds: brought.worlds, problems: brought.skipped, instance: Some(instance) })
}
