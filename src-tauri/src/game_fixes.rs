//! Brings in Mojang's fixes for the Minecraft versions and Java that are already installed (see
//! `wisp_core::launch::refresh`): a little after Wisp opens, then once a day, never while a game
//! is starting or running.

use std::time::Duration;

use tauri::{AppHandle, Manager};
use wisp_core::launch::{Refreshed, refresh};
use wisp_core::notifications::{Category, Notification};

use crate::{Launches, Network, Paths, SettingsState, current_settings, notifications, now_ms};

/// Opening Wisp and pressing Play come first.
const AFTER_OPENING: Duration = Duration::from_secs(45);
const BETWEEN_LOOKS: Duration = Duration::from_secs(24 * 60 * 60);
const WHILE_PLAYING: Duration = Duration::from_secs(5 * 60);

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(AFTER_OPENING).await;
        loop {
            while playing(&app) {
                tokio::time::sleep(WHILE_PLAYING).await;
            }
            let client = app.state::<Network>().downloads.clone();
            let files = app.state::<Paths>().game_files();
            let at_once = current_settings(&app.state::<SettingsState>()).concurrent_downloads as usize;
            let found = refresh(&client, &files, at_once, &|| !playing(&app)).await;
            if let Some(body) = in_words(&found) {
                crate::logs::info(wisp_core::applog::Category::Updates, "game_fixes", &body);
                let now = now_ms();
                let mut notification = Notification::new(format!("game-fixes:{now}"), Category::System, "Mojang's latest fixes are in", now).body(body);
                notification.group = Some("game-fixes".into());
                notifications::push(&app, notification, false);
            } else {
                crate::logs::noise(wisp_core::applog::Category::Updates, "game_fixes", "Checked Mojang version and Java fixes (nothing new)");
            }
            // A game that started meanwhile cut the look short: finish it once they're done.
            tokio::time::sleep(if playing(&app) { WHILE_PLAYING } else { BETWEEN_LOOKS }).await;
        }
    });
}

fn playing(app: &AppHandle) -> bool {
    app.state::<Launches>().0.lock().is_ok_and(|launches| !launches.is_empty())
}

/// "Updated Minecraft 26.1 and 26.2, and Java 25.0.5. Your next game uses them."
fn in_words(found: &Refreshed) -> Option<String> {
    if found.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    if !found.versions.is_empty() {
        parts.push(format!("Minecraft {}", list(&found.versions)));
    }
    if !found.java.is_empty() {
        parts.push(format!("Java {}", list(&found.java)));
    }
    Some(format!("Updated {}. Your next game uses them.", parts.join(", and ")))
}

/// "26.1, 26.2 and 26.3", or "26.1, 26.2 and 4 more" when there are many.
fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] if names.len() <= 4 => format!("{} and {last}", most.join(", ")),
        [first, second, rest @ ..] => format!("{first}, {second} and {} more", rest.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_it_updated() {
        let found = |versions: &[&str], java: &[&str]| Refreshed { versions: versions.iter().map(|v| v.to_string()).collect(), java: java.iter().map(|v| v.to_string()).collect() };
        assert_eq!(in_words(&found(&[], &[])), None);
        assert_eq!(in_words(&found(&["26.1"], &[])).unwrap(), "Updated Minecraft 26.1. Your next game uses them.");
        assert_eq!(in_words(&found(&["26.1", "26.2", "26.3"], &["25.0.5"])).unwrap(), "Updated Minecraft 26.1, 26.2 and 26.3, and Java 25.0.5. Your next game uses them.");
        assert_eq!(list(&["1", "2", "3", "4", "5"].map(String::from)), "1, 2 and 3 more");
    }
}
