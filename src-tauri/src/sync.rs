//! Cloud sync in the app: the sync page's commands, a loop that syncs in the background, and the
//! moments around a game (the newest copy before it starts, what changed right after it closes).
//! The work itself is `wisp_core::sync`; this decides when, and keeps the window told.
//!
//! The loop adapts: every half minute while a cloud app is still bringing files, every couple of
//! minutes while another computer is active, a check-in each minute while a game runs here (the
//! full sync waits for it to close), and every ten minutes when nothing's happening.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex as SyncMutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use wisp_core::device::DeviceInfo;
use wisp_core::sync::{self, Activity, Checked, CloudFolder, Context, Fetch, FetchError, LaunchCheck, Overview, Phase, Resolution, Scope, SyncPlan, Version};
use wisp_core::{HttpClient, modrinth};

use crate::{Launches, Network, Paths, SettingsState, current_settings, now_ms};

/// The sync page and badges listen for this (with the new overview).
const SYNC_EVENT: &str = "sync";
/// What's moving right now (None when nothing is), at most ten times a second.
const ACTIVITY_EVENT: &str = "sync-activity";

#[derive(Default)]
pub struct SyncHub {
    /// One sync at a time.
    lock: tokio::sync::Mutex<()>,
    /// Wakes the background loop early.
    wake: tokio::sync::Notify,
    started: AtomicBool,
    /// Games waiting to start: background syncing stops as soon as it's safe, and goes on later.
    launching: AtomicUsize,
}

/// Counts a game that's waiting to start, until dropped.
struct Launching<'a>(&'a AtomicUsize);

impl<'a> Launching<'a> {
    fn new(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count)
    }
}

impl Drop for Launching<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Mods come from Modrinth's CDN, checked against the SHA-1 the other computer recorded.
struct AppFetch {
    client: HttpClient,
}

impl Fetch for AppFetch {
    fn download(&self, url: &str, sha1: &str, target: &Path) -> Result<(), FetchError> {
        if !url.starts_with("https://cdn.modrinth.com/") {
            return Err(FetchError::Gone);
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|_| FetchError::Unreachable)?;
        }
        // Straight to the disk, a piece at a time: a mod can be a hundred megabytes.
        let temp = target.with_extension("wisp-sync");
        let done = tauri::async_runtime::block_on(async {
            let response = self.client.get(url).send().await.map_err(|_| FetchError::Unreachable)?;
            // Modrinth answering "not here" means the file was taken down; anything else is a
            // hiccup worth trying again later.
            if matches!(response.status().as_u16(), 403 | 404 | 410 | 451) {
                return Err(FetchError::Gone);
            }
            let mut response = response.error_for_status().map_err(|_| FetchError::Unreachable)?;
            let mut file = std::fs::File::create(&temp).map_err(|_| FetchError::Unreachable)?;
            while let Some(piece) = response.chunk().await.map_err(|_| FetchError::Unreachable)? {
                file.write_all(&piece).map_err(|_| FetchError::Unreachable)?;
            }
            file.sync_all().map_err(|_| FetchError::Unreachable)
        })
        .and_then(|()| match sync::sha1_of_file(&temp) {
            Ok(hash) if hash == sha1 => std::fs::rename(&temp, target).map_err(|_| FetchError::Unreachable),
            Ok(_) => Err(FetchError::Gone),
            Err(_) => Err(FetchError::Unreachable),
        });
        if done.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        done
    }

    fn known(&self, sha1s: &[String]) -> Option<HashMap<String, String>> {
        let mut found = HashMap::new();
        // Modrinth takes a few hundred hashes a request comfortably.
        for chunk in sha1s.chunks(400) {
            let versions = tauri::async_runtime::block_on(modrinth::versions_by_hashes(&self.client, chunk)).ok()?;
            for (hash, version) in versions {
                if let Some(file) = version.files.iter().find(|file| file.sha1.as_deref() == Some(hash.as_str())) {
                    found.insert(hash, file.url.clone());
                }
            }
        }
        Some(found)
    }
}

/// Whether an instance is being prepared or played here: sync leaves those alone.
fn playing(app: &AppHandle, id: &str) -> bool {
    app.try_state::<Launches>().is_some_and(|launches| launches.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains_key(id))
}

fn any_playing(app: &AppHandle) -> bool {
    app.try_state::<Launches>().is_some_and(|launches| !launches.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).is_empty())
}

/// Whether some sync work makes way for a game that's about to start.
#[derive(Clone, Copy, PartialEq)]
enum MakesWay {
    Yes,
    No,
}

/// Runs `act` with everything sync needs. Blocking: call it off the async runtime.
fn with_context<T>(app: &AppHandle, makes_way: MakesWay, act: impl FnOnce(&Context) -> T) -> T {
    let paths = app.state::<Paths>();
    let (data, instances, snapshots) = (paths.data.clone(), paths.instances(), paths.snapshots());
    let settings = current_settings(&app.state::<SettingsState>());
    let device = DeviceInfo::current();
    let fetch = AppFetch { client: app.state::<Network>().downloads.clone() };
    let emitter = app.clone();
    let last = SyncMutex::new(Instant::now() - Duration::from_secs(1));
    let activity = move |activity: Option<Activity>| {
        let mut last = last.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if activity.is_none() || last.elapsed() >= Duration::from_millis(100) {
            *last = Instant::now();
            let _ = emitter.emit(ACTIVITY_EVENT, activity);
        }
    };
    // Holding the list of launches keeps the instance from starting while its files change over;
    // everything slow was done before.
    let hold = |id: &str, work: &mut dyn FnMut()| {
        let Some(launches) = app.try_state::<Launches>() else {
            work();
            return true;
        };
        let launches = launches.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if launches.contains_key(id) {
            return false;
        }
        work();
        true
    };
    let hub = app.state::<SyncHub>();
    let ctx = Context {
        data: &data,
        instances: &instances,
        snapshots: &snapshots,
        prefs: &settings.sync,
        device: &device,
        fetch: &fetch,
        activity: &activity,
        playing: &|id| playing(app, id),
        hold: &hold,
        stop: &|| makes_way == MakesWay::Yes && hub.launching.load(Ordering::SeqCst) > 0,
        keep_restore_points: settings.journal.keep_restore_points as usize,
        now: now_ms,
    };
    act(&ctx)
}

/// Does some sync work off the async runtime, one at a time, then tells the window.
async fn locked<T: Send + 'static>(app: &AppHandle, makes_way: MakesWay, work: impl FnOnce(&Context) -> Result<T, String> + Send + 'static, overview: impl Fn(&T) -> Option<Overview>) -> Result<T, String> {
    let hub = app.state::<SyncHub>();
    let _one_at_a_time = hub.lock.lock().await;
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || with_context(&handle, makes_way, work)).await.map_err(|error| error.to_string())??;
    if let Some(overview) = overview(&result) {
        let _ = app.emit(SYNC_EVENT, &overview);
    }
    Ok(result)
}

async fn run_now(app: &AppHandle, instance: Option<String>) -> Result<Overview, String> {
    locked(
        app,
        MakesWay::Yes,
        move |ctx| {
            let scope = match &instance {
                Some(id) => Scope::Instance(id),
                None => Scope::Everything,
            };
            sync::run(ctx, scope).map_err(|error| error.to_string())
        },
        |overview| Some(overview.clone()),
    )
    .await
}

/// Tells the other computers what's being played here.
async fn check_in(app: &AppHandle) {
    let handle = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || with_context(&handle, MakesWay::No, sync::check_in)).await;
}

fn data(app: &AppHandle) -> PathBuf {
    app.state::<Paths>().data.clone()
}

/// Starts the background loop (once). It idles while sync is off.
pub fn start(app: &AppHandle) {
    if app.state::<SyncHub>().started.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Whatever a crash or power cut left half done is finished first, sync on or not.
        let handle = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let paths = handle.state::<Paths>();
            sync::finish_cut_off(&paths.data, &paths.instances(), &|id| playing(&handle, id), now_ms())
        })
        .await;
        let mut delay = Duration::from_secs(6);
        let mut last_full = Instant::now() - Duration::from_secs(3600);
        loop {
            let woken = {
                let hub = app.state::<SyncHub>();
                tokio::select! {
                    _ = tokio::time::sleep(delay) => false,
                    _ = hub.wake.notified() => true,
                }
            };
            let current = sync::overview(&data(&app));
            if current.folder.is_none() {
                delay = Duration::from_secs(600);
                continue;
            }
            if any_playing(&app) && !woken && last_full.elapsed() < Duration::from_secs(600) {
                // A game is running here: just say so (each minute), and leave the rest for later.
                check_in(&app).await;
                delay = Duration::from_secs(60);
                continue;
            }
            last_full = Instant::now();
            delay = match run_now(&app, None).await {
                Ok(overview) => {
                    match overview.phase {
                        Phase::Idle | Phase::Off => crate::logs::noise(wisp_core::applog::Category::Sync, "sync::loop", &format!("Sync finished ({:?})", overview.phase)),
                        Phase::Failed | Phase::Unreachable => crate::logs::warn(wisp_core::applog::Category::Sync, "sync::loop", &format!("Sync {:?}: {}", overview.phase, overview.message.as_deref().unwrap_or("unknown error"))),
                        phase => crate::logs::detail(wisp_core::applog::Category::Sync, "sync::loop", &format!("Sync phase: {phase:?}")),
                    }
                    next_delay(&overview, any_playing(&app))
                }
                Err(error) => {
                    crate::logs::warn(wisp_core::applog::Category::Sync, "sync::loop", &format!("Sync failed: {error}"));
                    Duration::from_secs(120)
                }
            };
        }
    });
}

fn next_delay(overview: &Overview, playing_here: bool) -> Duration {
    let now = now_ms();
    let others_active = overview.devices.iter().any(|device| !device.this && now - device.seen < 10 * 60 * 1000);
    match overview.phase {
        Phase::Waiting => Duration::from_secs(30),
        Phase::Unreachable | Phase::Failed => Duration::from_secs(120),
        Phase::NeedsUpdate => Duration::from_secs(600),
        _ if playing_here => Duration::from_secs(60),
        _ if others_active => Duration::from_secs(120),
        _ => Duration::from_secs(600),
    }
}

/// Asks the loop to sync now (settings changed, the window came back...).
pub fn wake(app: &AppHandle) {
    if let Some(hub) = app.try_state::<SyncHub>() {
        hub.wake.notify_one();
    }
}

/// A game just started here: tell the other computers straight away.
pub fn game_started(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if sync::overview(&data(&app)).folder.is_none() {
            return;
        }
        check_in(&app).await;
    });
}

/// A game just closed here (its restore points are taken): send what it changed.
pub fn game_closed(app: &AppHandle, instance_id: &str) {
    let app = app.clone();
    let id = instance_id.to_string();
    tauri::async_runtime::spawn(async move {
        if sync::overview(&data(&app)).folder.is_none() {
            return;
        }
        let _ = run_now(&app, Some(id)).await;
        // Then whatever had to wait for the game.
        wake(&app);
    });
}

// ── Commands ──

#[tauri::command]
pub async fn get_sync(app: AppHandle) -> Result<Overview, String> {
    Ok(sync::overview(&data(&app)))
}

/// The cloud folders on this computer, the likeliest first.
#[tauri::command]
pub async fn get_sync_folders(app: AppHandle) -> Result<Vec<CloudFolder>, String> {
    let data = data(&app);
    tauri::async_runtime::spawn_blocking(move || sync::detect(&sync::this_device(&data))).await.map_err(|error| error.to_string())
}

/// Lets the player pick any folder to sync through.
#[tauri::command]
pub async fn pick_sync_folder(app: AppHandle) -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title("Choose a folder to keep your worlds in").blocking_pick_folder())
        .await
        .map_err(|error| error.to_string())?;
    Ok(picked.and_then(|path| path.into_path().ok()).map(|path| path.to_string_lossy().into_owned()))
}

/// Turns sync on with a cloud folder (Wisp's own folder goes inside it), and syncs.
#[tauri::command]
pub async fn start_sync(path: String, app: AppHandle) -> Result<Overview, String> {
    let folder = sync::wisp_folder_in(Path::new(&path));
    if !folder.parent().is_some_and(Path::is_dir) {
        return Err("That folder isn't there any more.".into());
    }
    let overview = locked(&app, MakesWay::Yes, move |ctx| sync::connect(ctx, &folder).map_err(|error| format!("Couldn't set up sync there: {error}")), |overview| Some(overview.clone())).await?;
    crate::logs::info(wisp_core::applog::Category::Sync, "sync", "Enabled cloud sync");
    start(&app);
    Ok(overview)
}

/// Turns sync off here. Nothing is deleted anywhere.
#[tauri::command]
pub async fn stop_sync(app: AppHandle) -> Result<Overview, String> {
    let overview = locked(&app, MakesWay::No, |ctx| sync::disconnect(ctx).map_err(|error| error.to_string()), |overview| Some(overview.clone())).await?;
    crate::logs::info(wisp_core::applog::Category::Sync, "sync", "Turned off cloud sync");
    Ok(overview)
}

#[tauri::command]
pub async fn sync_now(app: AppHandle) -> Result<Overview, String> {
    crate::logs::info(wisp_core::applog::Category::Sync, "sync", "Manual sync started");
    run_now(&app, None).await
}

/// Settles a world that changed here and on another computer.
#[tauri::command]
pub async fn resolve_sync(key: String, resolution: Resolution, app: AppHandle) -> Result<Overview, String> {
    crate::logs::info(wisp_core::applog::Category::Sync, "sync", &format!("Resolved sync conflict for {key} ({resolution:?})"));
    locked(&app, MakesWay::No, move |ctx| sync::resolve(ctx, &key, resolution).map_err(|error| error.to_string()), |overview| Some(overview.clone())).await
}

/// Brings a world or instance that's only in the cloud here.
#[tauri::command]
pub async fn bring_sync_item(key: String, app: AppHandle) -> Result<Overview, String> {
    locked(&app, MakesWay::Yes, move |ctx| sync::fetch_item(ctx, &key).map_err(|error| error.to_string()), |overview| Some(overview.clone())).await
}

/// Takes a world out of the cloud (every computer keeps its copy).
#[tauri::command]
pub async fn remove_sync_item(key: String, app: AppHandle) -> Result<Overview, String> {
    locked(&app, MakesWay::No, move |ctx| sync::take_out(ctx, &key).map_err(|error| error.to_string()), |overview| Some(overview.clone())).await
}

/// Just before Play: brings the newest copy of the instance and its worlds, and says what (if
/// anything) the player should decide first.
#[tauri::command]
pub async fn check_launch(instance_id: String, app: AppHandle) -> Result<LaunchCheck, String> {
    let hub = app.state::<SyncHub>();
    let check = {
        // Whatever sync is doing makes way.
        let _waiting = Launching::new(&hub.launching);
        locked(&app, MakesWay::No, move |ctx| sync::before_launch(ctx, &instance_id).map_err(|error| error.to_string()), |_| None).await?
    };
    let overview = sync::overview(&data(&app));
    if overview.folder.is_some() {
        let _ = app.emit(SYNC_EVENT, overview);
    }
    Ok(check)
}

/// What turning sync on with a folder would move, and whether it would work. Writes nothing.
#[tauri::command]
pub async fn plan_sync(path: String, app: AppHandle) -> Result<SyncPlan, String> {
    looking(&app, move |ctx| sync::plan_ahead(ctx, &sync::wisp_folder_in(Path::new(&path))).map_err(|error| error.to_string())).await
}

/// The versions of a world or instance in the cloud, newest first.
#[tauri::command]
pub async fn get_sync_history(key: String, app: AppHandle) -> Result<Vec<Version>, String> {
    looking(&app, move |ctx| sync::versions(ctx, &key).map_err(|error| error.to_string())).await
}

/// Only looks at things, so it needn't wait for a sync that's running.
async fn looking<T: Send + 'static>(app: &AppHandle, look: impl FnOnce(&Context) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || with_context(&handle, MakesWay::No, look)).await.map_err(|error| error.to_string())?
}

/// Goes back to an earlier version, or brings it back as a world of its own.
#[tauri::command]
pub async fn restore_sync_version(key: String, commit: String, as_copy: bool, app: AppHandle) -> Result<Overview, String> {
    locked(&app, MakesWay::No, move |ctx| sync::restore_version(ctx, &key, &commit, as_copy).map_err(|error| error.to_string()), |overview| Some(overview.clone())).await
}

/// Reads every file in the sync folder and repairs what it can.
#[tauri::command]
pub async fn check_sync(app: AppHandle) -> Result<Checked, String> {
    locked(&app, MakesWay::Yes, |ctx| sync::check_folder(ctx).map_err(|error| error.to_string()), |_| None).await
}

/// Cloud storage this build can sign in to without its app: none, until Wisp is registered with
/// Microsoft and Google.
#[tauri::command]
pub async fn get_sync_sign_ins() -> Result<Vec<SignIn>, String> {
    Ok(Vec::new())
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignIn {
    kind: String,
    label: String,
}

#[tauri::command]
pub async fn sign_in_sync(kind: String) -> Result<Overview, String> {
    let _ = kind;
    Err("This version of Wisp can't sign in to cloud storage itself yet. Install its app and pick its folder instead.".into())
}

/// Shows the sync folder in Finder or Explorer.
#[tauri::command]
pub async fn open_sync_folder(app: AppHandle) -> Result<(), String> {
    let folder = sync::overview(&data(&app)).folder.ok_or("Sync is off.")?;
    app.opener().open_path(folder.path.to_string_lossy(), None::<&str>).map_err(|error| error.to_string())
}
