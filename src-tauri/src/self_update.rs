//! Wisp updating itself: looking for a newer build, and bringing it down over connections that
//! don't get stuck (see `wisp_core::steady`). The updater checks every update's signature before
//! it replaces anything.

use std::sync::Mutex as SyncMutex;
use std::time::Duration;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterBuilder, UpdaterExt};
use wisp_core::steady::{self, Going, Patience};

use crate::{UpdatesOn, tester_updates};

/// The update last offered, so installing it needs no second look.
#[derive(Default)]
pub struct Offered(SyncMutex<Option<Update>>);

/// How far the download has got between progress reports.
const REPORT_EVERY: u64 = 256 * 1024;

/// The updater, on a web client that doesn't wait on GitHub's dead addresses.
pub fn updater(app: &AppHandle) -> UpdaterBuilder {
    app.updater_builder().timeout(Duration::from_secs(20)).configure_client(|client| steady::answering(client).connect_timeout(Duration::from_secs(8)))
}

/// For a progress bar.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    done: u64,
    total: Option<u64>,
    /// Between connections: just starting, or swapping one that let us down for another.
    connecting: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Newer {
    version: String,
    notes: String,
}

/// Whether there's a newer Wisp.
#[tauri::command]
pub async fn check_for_update(app: AppHandle, on: State<'_, UpdatesOn>, offered: State<'_, Offered>) -> Result<Option<Newer>, String> {
    if !on.0 {
        return Ok(None);
    }
    let updater = updater(&app).build().map_err(|error| error.to_string())?;
    let mut found = updater.check().await;
    if found.is_err() {
        // Once more: a dropped connection is over in a moment.
        tokio::time::sleep(Duration::from_secs(1)).await;
        found = updater.check().await;
    }
    let found = match found {
        Ok(found) => found,
        Err(error) => {
            crate::logs::warn(wisp_core::applog::Category::Updates, "self_update", &format!("Update check failed: {error}"));
            return Err(error.to_string());
        }
    };
    let newer = found.as_ref().map(|update| Newer { version: update.version.clone(), notes: update.body.clone().unwrap_or_default() });
    if let Some(next) = &newer {
        crate::logs::info(wisp_core::applog::Category::Updates, "self_update", &format!("Update available: {}", next.version));
    } else {
        crate::logs::noise(wisp_core::applog::Category::Updates, "self_update", "Checked for updates (up to date)");
    }
    *offered.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = found;
    Ok(newer)
}

/// Brings down the update last offered and installs it. On Windows the installer takes over from
/// here and starts Wisp again; elsewhere the caller restarts Wisp.
#[tauri::command]
pub async fn install_update(offered: State<'_, Offered>, on_progress: Channel<Progress>) -> Result<(), String> {
    let update = offered.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone().ok_or("There's no newer Wisp right now.")?;
    crate::logs::info(wisp_core::applog::Category::Updates, "self_update", &format!("Installing update {}", update.version));
    install(update, tester_updates::own_key()?, on_progress).await
}

/// Downloads an update, unlocks it if it's a tester build's, and installs it.
pub async fn install(update: Update, key: Option<[u8; 32]>, on_progress: Channel<Progress>) -> Result<(), String> {
    let mut reported = 0;
    let bundle = steady::fetch(update.download_url.as_str(), Patience::default(), &mut |going| {
        let (done, total, connecting) = match going {
            Going::Connecting { done, total } => (done, total, true),
            Going::Got { done, total } => (done, total, false),
        };
        if connecting || done < reported || done - reported >= REPORT_EVERY || Some(done) == total {
            reported = done;
            let _ = on_progress.send(Progress { done, total, connecting });
        }
    })
    .await
    .map_err(|error| format!("Couldn't download the update: {error}. Try again in a moment."))?;
    tauri::async_runtime::spawn_blocking(move || {
        let bundle = match key {
            Some(key) => wisp_core::tester::open(&key, bundle)?,
            None => bundle,
        };
        // This checks the bundle against the update's signature before anything is replaced.
        update.install(bundle).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}
