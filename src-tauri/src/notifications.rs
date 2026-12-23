//! The notification centre: everything worth telling the player (friend requests, messages,
//! invites, their servers, joins), kept in a list behind the bell, with an alert when the rules
//! say so: a toast inside Wisp, or the system's own notification when Wisp isn't in front. The
//! list and the rules live in wisp_core::notifications.

use std::sync::Mutex as SyncMutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use wisp_core::notifications::{Alert, Moment, Notification, NotificationLog, NotificationStore, Target};

use crate::{Launches, SettingsState};

/// Sent with each new notification, and when the list changes (`notification` is then null).
pub const NOTIFICATION_EVENT: &str = "notification";

pub struct Notifications {
    store: NotificationStore,
    log: SyncMutex<NotificationLog>,
    /// The conversation open on screen, so its messages don't pop up while you read them.
    viewing: SyncMutex<Option<String>>,
}

impl Notifications {
    pub fn new(dir: std::path::PathBuf) -> Self {
        let store = NotificationStore::new(dir);
        let log = store.load();
        Self { store, log: SyncMutex::new(log), viewing: SyncMutex::new(None) }
    }

    fn change<T>(&self, change: impl FnOnce(&mut NotificationLog) -> T) -> T {
        let mut log = self.log.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let result = change(&mut log);
        let _ = self.store.save(&log);
        result
    }

    fn unread(&self) -> usize {
        self.log.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).unread()
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NotificationEvent {
    notification: Option<Notification>,
    alert: Alert,
    unread: usize,
}

fn emit(app: &AppHandle, notification: Option<Notification>, alert: Alert) {
    let unread = app.state::<Notifications>().unread();
    let _ = app.emit(NOTIFICATION_EVENT, NotificationEvent { notification, alert, unread });
}

/// What's going on right now, for the alert rules.
fn moment(app: &AppHandle, muted: bool) -> Moment {
    let focused = app.get_webview_window("main").is_some_and(|window| window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false));
    let playing = app.try_state::<Launches>().is_some_and(|launches| {
        launches.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).values().any(|slot| matches!(slot.last, wisp_core::launch::LaunchUpdate::Running { .. }))
    });
    let busy = crate::social::is_busy(app);
    let viewing = viewing(app);
    Moment { focused, playing, busy, viewing, muted }
}

/// Adds a notification to the list and alerts as the rules and settings say. `muted` is for a
/// muted friend's messages: kept, never alerting.
pub fn push(app: &AppHandle, notification: Notification, muted: bool) {
    let Some(state) = app.try_state::<Notifications>() else {
        return;
    };
    let prefs = app.try_state::<SettingsState>().map(|settings| crate::current_settings(&settings).notifications).unwrap_or_default();
    let moment = moment(app, muted);
    let alert = wisp_core::notifications::alert_for(&notification, &prefs, &moment);
    // Looking at it already: it goes in the list as read.
    let looking = alert == Alert::Quiet && moment.focused && matches!(&notification.target, Some(Target::Conversation { conversation }) if moment.viewing.as_deref() == Some(conversation.as_str()));
    let shown = state.change(|log| {
        let mut shown = log.push(notification);
        if looking {
            log.mark_read(&shown.id);
            shown.read = true;
        }
        shown
    });
    if alert == Alert::Desktop {
        let mut builder = app.notification().builder().title(&shown.title);
        if let Some(body) = &shown.body {
            builder = builder.body(body);
        }
        let _ = builder.show();
    }
    if shown.category == wisp_core::notifications::Category::Messages {
        // Never record chat message text on disk; log only the notification title/category.
        crate::logs::detail(wisp_core::applog::Category::Friends, "notifications", &format!("Notification (Messages): {}", shown.title));
    } else {
        crate::logs::detail(wisp_core::applog::Category::System, "notifications", &format!("Notification ({:?}): {}", shown.category, shown.title));
    }
    emit(app, Some(shown), alert);
}

/// Marks read whatever leads to `target` (a conversation opened).
pub fn read_for(app: &AppHandle, target: &Target) {
    let Some(state) = app.try_state::<Notifications>() else {
        return;
    };
    if state.change(|log| log.mark_read_for(target)) > 0 {
        emit(app, None, Alert::Quiet);
    }
}

/// Marks read what a linked phone showed, up to a moment.
pub fn seen_on_phone(app: &AppHandle, until: i64) {
    let Some(state) = app.try_state::<Notifications>() else {
        return;
    };
    if state.change(|log| log.mark_seen(until)) > 0 {
        emit(app, None, Alert::Quiet);
    }
}

/// Takes away notifications whose buttons are all done with (a request answered elsewhere).
pub fn settle(app: &AppHandle, done: impl Fn(&wisp_core::notifications::Action) -> bool) {
    let Some(state) = app.try_state::<Notifications>() else {
        return;
    };
    if state.change(|log| log.settle(done)) > 0 {
        emit(app, None, Alert::Quiet);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationList {
    items: Vec<Notification>,
    unread: usize,
}

fn list(state: &Notifications) -> NotificationList {
    let log = state.log.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    NotificationList { items: log.items.clone(), unread: log.unread() }
}

#[tauri::command]
pub async fn get_notifications(state: State<'_, Notifications>) -> Result<NotificationList, String> {
    Ok(list(&state))
}

#[tauri::command]
pub async fn mark_notification_read(id: String, app: AppHandle, state: State<'_, Notifications>) -> Result<NotificationList, String> {
    if state.change(|log| log.mark_read(&id)) {
        emit(&app, None, Alert::Quiet);
    }
    Ok(list(&state))
}

#[tauri::command]
pub async fn mark_all_notifications_read(app: AppHandle, state: State<'_, Notifications>) -> Result<NotificationList, String> {
    if state.change(|log| log.mark_all_read()) > 0 {
        emit(&app, None, Alert::Quiet);
    }
    Ok(list(&state))
}

#[tauri::command]
pub async fn dismiss_notification(id: String, app: AppHandle, state: State<'_, Notifications>) -> Result<NotificationList, String> {
    if state.change(|log| log.dismiss(&id)) {
        emit(&app, None, Alert::Quiet);
    }
    Ok(list(&state))
}

#[tauri::command]
pub async fn clear_notifications(app: AppHandle, state: State<'_, Notifications>) -> Result<NotificationList, String> {
    state.change(NotificationLog::clear);
    emit(&app, None, Alert::Quiet);
    Ok(list(&state))
}

/// The conversation on screen (none when the player looks elsewhere): its messages don't pop up.
pub fn set_viewing(app: &AppHandle, conversation: Option<String>) {
    let Some(state) = app.try_state::<Notifications>() else {
        return;
    };
    *state.viewing.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = conversation.clone();
    if let Some(conversation) = conversation {
        read_for(app, &Target::Conversation { conversation });
    }
}

/// The conversation on screen, if any.
pub fn viewing(app: &AppHandle) -> Option<String> {
    app.try_state::<Notifications>().and_then(|state| state.viewing.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone())
}

/// A desktop notification to check they show (Settings, Notifications).
#[tauri::command]
pub async fn test_desktop_notification(app: AppHandle) -> Result<(), String> {
    app.notification().builder().title("Notifications are on").body("This is how Wisp tells you things while it's in the background.").show().map_err(|error| error.to_string())
}
