//! Wisp's unified application logger (see `wisp_core::applog`): initialized first in `setup()` so
//! startup, settings, instances, mods, worlds, Minecraft stdout/stderr, sync, hosting, friends,
//! updates, panics, and frontend UI events all land in `<data>/logs/app/`.
//!
//! Live entries go to the webview on `app-log` in small batches (every ~250 ms), and only while
//! the Logs page is open: a game's output never wakes a window nobody reads it in.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as SyncMutex, OnceLock};
use std::time::Duration;

use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use wisp_core::applog::minecraft::Tracker as McTracker;
use wisp_core::applog::{
    AppLog, Category, LogDay, LogEntry, LogLevel, LogPage, LogQuery, LogUsage, RetentionConfig, Verbosity,
};
use wisp_core::settings::LogPrefs;

use crate::{Paths, now_ms};

/// Sent with a batch (`Vec<LogEntry>`) of newly recorded entries for live log views.
pub const APP_LOG_EVENT: &str = "app-log";

const FLUSH_INTERVAL: Duration = Duration::from_millis(250);
const MAX_PENDING_EMIT: usize = 400;
const MAX_UI_BATCH: usize = 200;

static GLOBAL: OnceLock<Logger> = OnceLock::new();

struct Logger {
    store: Arc<AppLog>,
    pending_emit: Arc<SyncMutex<Vec<LogEntry>>>,
}

/// Whether the Logs page is open and following along.
static WATCHED: AtomicBool = AtomicBool::new(false);
/// Wakes the sender when it opens. Until then it sleeps.
static OPENED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Initializes the global logger and starts its batched live-event emitter. Safe to call once;
/// later calls are ignored.
pub fn init(app: &AppHandle, data_dir: &std::path::Path, prefs: &LogPrefs, secrets: Vec<String>) {
    let store = Arc::new(AppLog::new(
        data_dir.join("logs").join("app"),
        RetentionConfig::from_prefs(prefs.retention_days, prefs.max_total_mb),
    ));
    store.set_secrets(secrets);
    if let Ok(home) = app.path().home_dir() {
        store.redactor().set_home(&home);
    }
    let pending_emit = Arc::new(SyncMutex::new(Vec::new()));
    let _ = GLOBAL.set(Logger { store, pending_emit: pending_emit.clone() });

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(FLUSH_INTERVAL);
        // After a sleep it carries on from now, rather than catching up on every tick it missed.
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            if !WATCHED.load(Ordering::Relaxed) {
                OPENED.notified().await;
                continue;
            }
            // The window closed with the page open, as it can for a game.
            if app.get_webview_window(crate::away::MAIN).is_none() {
                WATCHED.store(false, Ordering::Relaxed);
                pending_emit.lock().unwrap_or_else(|p| p.into_inner()).clear();
                continue;
            }
            let batch = {
                let mut queue = pending_emit.lock().unwrap_or_else(|p| p.into_inner());
                if queue.is_empty() {
                    continue;
                }
                std::mem::take(&mut *queue)
            };
            let _ = app.emit(APP_LOG_EVENT, batch);
        }
    });
}

/// Updates secret values redacted before writing to disk.
pub fn set_secrets(secrets: Vec<String>) {
    if let Some(logger) = GLOBAL.get() {
        logger.store.set_secrets(secrets);
    }
}

/// Updates retention limits after Settings → Logs changes.
pub fn apply_prefs(prefs: &LogPrefs) {
    if let Some(logger) = GLOBAL.get() {
        logger.store.set_retention(RetentionConfig::from_prefs(prefs.retention_days, prefs.max_total_mb));
    }
}

/// Records an already-constructed entry (best effort; logging must never break launcher actions).
pub fn record(entry: LogEntry) {
    let Some(logger) = GLOBAL.get() else {
        return;
    };
    let Ok(redacted) = logger.store.record(entry) else {
        return;
    };
    if !WATCHED.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut queue) = logger.pending_emit.lock() {
        if queue.len() >= MAX_PENDING_EMIT {
            let drop_count = queue.len() + 1 - MAX_PENDING_EMIT;
            queue.drain(..drop_count);
        }
        queue.push(redacted);
    }
}

/// Shorthand for recording an ordinary entry.
pub fn note(level: LogLevel, category: Category, source: &str, summary: &str) {
    record(LogEntry::new(now_ms(), level, category, source, summary));
}

pub fn info(category: Category, source: &str, summary: &str) {
    note(LogLevel::Info, category, source, summary);
}

pub fn warn(category: Category, source: &str, summary: &str) {
    note(LogLevel::Warn, category, source, summary);
}

pub fn detail(category: Category, source: &str, summary: &str) {
    record(LogEntry::new(now_ms(), LogLevel::Debug, category, source, summary).tier(Verbosity::Detailed));
}

pub fn noise(category: Category, source: &str, summary: &str) {
    record(LogEntry::new(now_ms(), LogLevel::Info, category, source, summary).noise(true));
}

pub fn info_instance(category: Category, source: &str, instance_id: &str, instance_name: Option<&str>, summary: &str) {
    record(
        LogEntry::new(now_ms(), LogLevel::Info, category, source, summary)
            .instance(Some(instance_id), instance_name),
    );
}

pub fn warn_instance(category: Category, source: &str, instance_id: &str, instance_name: Option<&str>, summary: &str) {
    record(
        LogEntry::new(now_ms(), LogLevel::Warn, category, source, summary)
            .instance(Some(instance_id), instance_name),
    );
}

pub fn error_instance(category: Category, source: &str, instance_id: &str, instance_name: Option<&str>, summary: &str) {
    record(
        LogEntry::new(now_ms(), LogLevel::Error, category, source, summary)
            .instance(Some(instance_id), instance_name),
    );
}

/// Bridges a connection-log entry (`src-tauri/src/connections.rs`) into the unified log.
pub fn from_netlog(server: Option<&str>, join: Option<&str>, level: wisp_core::netlog::Level, area: &str, text: &str) {
    let mapped_level = match level {
        wisp_core::netlog::Level::Info => LogLevel::Info,
        wisp_core::netlog::Level::Warn => LogLevel::Warn,
        wisp_core::netlog::Level::Problem => LogLevel::Error,
    };
    let category = match area {
        "server" | "mods" | "roles" | "moderation" | "voice" | "players" | "chat" => Category::Hosting,
        _ => Category::Connections,
    };
    let tier = match mapped_level {
        LogLevel::Error => Verbosity::Quiet,
        LogLevel::Warn => Verbosity::Default,
        _ => Verbosity::Detailed,
    };
    let is_noise = matches!(area, "check") && mapped_level == LogLevel::Info;
    let mut entry = LogEntry::new(now_ms(), mapped_level, category, &format!("netlog::{area}"), text)
        .tier(tier)
        .server(server)
        .noise(is_noise);
    if let Some(joined) = join {
        entry = entry.data(serde_json::json!({ "join": joined }));
    }
    record(entry);
}

/// Mirrors a journal event into the unified log so Settings → Logs shows the full history too.
pub fn from_journal(instance_id: Option<&str>, instance_name: Option<&str>, world: Option<&str>, event: &wisp_core::journal::Event) {
    use wisp_core::journal::Event;
    let (category, level, summary, detail): (Category, LogLevel, String, Option<String>) = match event {
        Event::Session { crashed, label, worlds, servers, started_at, ended_at, .. } => {
            let secs = ((ended_at - started_at).max(0) / 1000) as u64;
            let level = if *crashed { LogLevel::Error } else { LogLevel::Info };
            let status = if *crashed { "crashed" } else { "closed" };
            let summary = format!("Session {status} ({label}, {secs}s)");
            let mut extra = Vec::new();
            if !worlds.is_empty() {
                extra.push(format!("Worlds: {}", worlds.join(", ")));
            }
            if !servers.is_empty() {
                extra.push(format!("Servers: {}", servers.join(", ")));
            }
            (Category::Launch, level, summary, (!extra.is_empty()).then(|| extra.join("\n")))
        }
        Event::Note { .. } => (Category::Worlds, LogLevel::Info, "Saved a journal note".into(), None),
        Event::RestorePoint { reason, files, total_bytes, label, .. } => {
            let what = label.as_deref().unwrap_or("automatic");
            (Category::Worlds, LogLevel::Info, format!("Created restore point ({what}, {reason:?})"), Some(format!("{files} files, {total_bytes} bytes")))
        }
        Event::Restored { snapshot } => (Category::Worlds, LogLevel::Info, format!("Restored world from snapshot {snapshot}"), None),
        Event::ContentAdded { title, project_type, version, dependencies, .. } => {
            let deps = if *dependencies > 0 { format!(" (+{dependencies} dependencies)") } else { String::new() };
            (Category::Mods, LogLevel::Info, format!("Added {project_type} \"{title}\" {version}{deps}"), None)
        }
        Event::ContentRemoved { title, project_type, .. } => (Category::Mods, LogLevel::Info, format!("Removed {project_type} \"{title}\""), None),
        Event::InstanceCreated { name, label } => (Category::Instances, LogLevel::Info, format!("Created instance \"{name}\" ({label})"), None),
        Event::ModpackInstalled { title, version } => (Category::Instances, LogLevel::Info, format!("Installed modpack \"{title}\" {version}"), None),
        Event::ModpackUpdated { title, from, to } => (Category::Instances, LogLevel::Info, format!("Updated modpack \"{title}\" ({from} → {to})"), None),
        Event::VersionChanged { from, to } => (Category::Instances, LogLevel::Info, format!("Changed version ({from} → {to})"), None),
        Event::InstanceDuplicated { from } => (Category::Instances, LogLevel::Info, format!("Duplicated instance from \"{from}\""), None),
        Event::WorldImported { name } => (Category::Worlds, LogLevel::Info, format!("Imported world \"{name}\""), None),
        Event::WorldExported { name } => (Category::Worlds, LogLevel::Info, format!("Exported world \"{name}\""), None),
        Event::WorldDeleted { name } => (Category::Worlds, LogLevel::Warn, format!("Deleted world \"{name}\""), None),
        Event::Fixed { found, fixed, after_crash, .. } => {
            let when = if *after_crash { "after crash" } else { "before launch" };
            (Category::Fixes, LogLevel::Info, format!("Applied {} fix(es) {when}", fixed.len()), Some(format!("Found:\n{}\nFixed:\n{}", found.join("\n"), fixed.join("\n"))))
        }
        Event::FixUndone { fix } => (Category::Fixes, LogLevel::Info, format!("Undid fix {fix}"), None),
    };
    let mut entry = LogEntry::new(now_ms(), level, category, "journal", &summary)
        .instance(instance_id, instance_name)
        .world(world);
    if let Some(detail) = detail {
        entry = entry.detail(detail);
    }
    record(entry);
}

/// Returns a line listener that parses every Minecraft stdout/stderr line for one running launch.
pub fn minecraft_listener(instance_id: String, instance_name: String, quick_play_world: Option<String>) -> (Arc<SyncMutex<McTracker>>, wisp_core::launch::OnStreamLine) {
    let tracker = Arc::new(SyncMutex::new(McTracker::new(instance_id, instance_name, quick_play_world.as_deref())));
    let shared = tracker.clone();
    let hook: wisp_core::launch::OnStreamLine = Arc::new(move |stream, line| {
        let entries = {
            let mut guard = shared.lock().unwrap_or_else(|p| p.into_inner());
            guard.feed(now_ms(), stream, line)
        };
        for entry in entries {
            record(entry);
        }
    });
    (tracker, hook)
}

/// Flushes any buffered mod list after Minecraft exits.
pub fn finish_minecraft(tracker: &Arc<SyncMutex<McTracker>>) {
    let entries = tracker.lock().unwrap_or_else(|p| p.into_inner()).finish(now_ms());
    for entry in entries {
        record(entry);
    }
}

fn store() -> Result<Arc<AppLog>, String> {
    GLOBAL.get().map(|logger| logger.store.clone()).ok_or_else(|| "Logs aren't ready yet.".into())
}

// ── Tauri commands ──

/// The Logs page opened or closed (or paused): live entries are sent only in between.
#[tauri::command]
pub fn watch_app_logs(on: bool) {
    WATCHED.store(on, Ordering::Relaxed);
    if on {
        OPENED.notify_one();
    }
    if let Some(logger) = GLOBAL.get() {
        logger.pending_emit.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }
}

#[tauri::command]
pub async fn get_app_log_days(utc_offset_minutes: i32) -> Result<Vec<LogDay>, String> {
    let store = store()?;
    tauri::async_runtime::spawn_blocking(move || store.list_days(utc_offset_minutes))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn query_app_logs(query: LogQuery) -> Result<LogPage, String> {
    let store = store()?;
    tauri::async_runtime::spawn_blocking(move || store.query(&query))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_app_log_usage() -> Result<LogUsage, String> {
    let store = store()?;
    tauri::async_runtime::spawn_blocking(move || store.usage())
        .await
        .map_err(|error| error.to_string())
}

/// Exports matching entries as `.txt` or `.jsonl` using the system save dialog.
#[tauri::command]
pub async fn export_app_log(query: LogQuery, format: String, label: Option<String>, app: AppHandle) -> Result<Option<String>, String> {
    let store = store()?;
    let is_jsonl = format.eq_ignore_ascii_case("jsonl");
    let ext = if is_jsonl { "jsonl" } else { "txt" };
    let slug: String = label
        .unwrap_or_else(|| "wisp-logs".into())
        .chars()
        .map(|c| if c.is_alphanumeric() || "-_".contains(c) { c } else { '-' })
        .collect();
    let dialog_app = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        dialog_app
            .dialog()
            .file()
            .set_title("Export Wisp logs")
            .set_file_name(format!("{slug}.{ext}"))
            .add_filter(if is_jsonl { "JSON Lines" } else { "Text log" }, &[ext])
            .blocking_save_file()
    })
    .await
    .map_err(|error| error.to_string())?;
    let Some(target) = picked.and_then(|file| file.into_path().ok()) else {
        return Ok(None);
    };
    let out = target.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let entries = store.export_entries(&query);
        let content = if is_jsonl {
            AppLog::format_jsonl(&entries)
        } else {
            let header = format!(
                "Wisp {} log export ({} entries, verbosity: {:?}, hide noise: {})",
                env!("CARGO_PKG_VERSION"),
                entries.len(),
                query.verbosity,
                query.hide_noise
            );
            AppLog::format_text(&entries, &header)
        };
        std::fs::write(&out, content).map_err(|error| format!("Couldn't save the log: {error}"))?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|error| error.to_string())??;
    info(Category::System, "logs", &format!("Exported logs as {ext} to {}", target.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
    Ok(Some(target.to_string_lossy().into_owned()))
}

#[tauri::command]
pub async fn clear_app_logs(start_ms: Option<i64>, end_ms: Option<i64>) -> Result<u64, String> {
    let store = store()?;
    let freed = tauri::async_runtime::spawn_blocking(move || store.clear(start_ms, end_ms))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("Couldn't clear logs: {error}"))?;
    info(Category::System, "logs", &format!("Cleared logs ({freed} bytes freed)"));
    Ok(freed)
}

#[tauri::command]
pub async fn open_logs_folder(app: AppHandle, paths: State<'_, Paths>) -> Result<(), String> {
    let dir = paths.data.join("logs");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|error| error.to_string())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiLogInput {
    pub at: Option<i64>,
    pub level: LogLevel,
    pub tier: Option<Verbosity>,
    pub category: Category,
    pub source: String,
    pub summary: String,
    pub detail: Option<String>,
    #[serde(default)]
    pub noise: bool,
    pub instance_id: Option<String>,
    pub instance_name: Option<String>,
    pub data: Option<serde_json::Value>,
}

/// Receives batched UI/frontend events (page navigation, key clicks, React/window errors).
#[tauri::command]
pub async fn record_ui_log(entries: Vec<UiLogInput>) -> Result<(), String> {
    for input in entries.into_iter().take(MAX_UI_BATCH) {
        let tier = input.tier.unwrap_or_else(|| {
            if matches!(input.level, LogLevel::Error | LogLevel::Fatal) {
                Verbosity::Quiet
            } else if input.level == LogLevel::Warn {
                Verbosity::Default
            } else {
                Verbosity::Detailed
            }
        });
        let mut entry = LogEntry::new(input.at.unwrap_or_else(now_ms), input.level, input.category, &input.source, &input.summary)
            .tier(tier)
            .noise(input.noise)
            .instance(input.instance_id.as_deref(), input.instance_name.as_deref());
        if let Some(detail) = input.detail {
            entry = entry.detail(detail);
        }
        if let Some(data) = input.data {
            entry = entry.data(data);
        }
        record(entry);
    }
    Ok(())
}
