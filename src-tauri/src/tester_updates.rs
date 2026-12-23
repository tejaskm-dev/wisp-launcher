//! Tester builds update themselves too, from a channel of their own. A tester build can play
//! without a Microsoft account, so its installers are never published: each tester run locks its
//! update files with a key only tester builds carry and puts them, with a feed of their own
//! (tester.json), beside the public one. Anyone else sees sealed files. A tester build downloads its
//! update, unlocks it, and hands it to the updater, which checks the usual signature before anything
//! is replaced.
//!
//! The key comes from a tester code, like `WISP-7KQ2-…`: the release workflow derives the code from
//! the update signing secret (scripts/tester-updates.mjs) and builds it into tester builds, which
//! show it so their owner can invite someone. Pasted into any other copy of Wisp that updates
//! itself, the code brings the newest tester build down in that copy's place.

use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Url};
use wisp_core::tester::{Code, check_for, format_code, key_for, parse_code};

use crate::UpdatesOn;
use crate::self_update::{self, Progress};

/// The tester code built into tester builds (nothing in any other build).
const CODE: Option<&str> = option_env!("WISP_TESTER_CODE");

/// Whether this build takes its updates from the tester channel.
pub fn on() -> bool {
    code().is_some()
}

fn code() -> Option<Code> {
    parse_code(CODE?)
}

/// Whether the build offered is newer than this one: by version, then by tester build number (the
/// 145 in `0.1.8+145`).
pub fn newer(current: (u64, u64, u64, &str), offered: (u64, u64, u64, &str)) -> bool {
    let number = |build: &str| build.parse::<u64>().unwrap_or(0);
    (offered.0, offered.1, offered.2, number(offered.3)) > (current.0, current.1, current.2, number(current.3))
}

/// The key this build's own updates are locked with (None: they aren't locked).
pub fn own_key() -> Result<Option<[u8; 32]>, String> {
    code().map(|code| key_for(&code)).transpose()
}

/// This build's tester code, to invite someone with. None outside tester builds.
#[tauri::command]
pub fn get_tester_code() -> Option<String> {
    code().map(|code| format_code(&code))
}

/// Switches this copy of Wisp to tester builds: checks the code against the tester feed, then
/// brings down the newest tester build, unlocked with the code, in this one's place.
#[tauri::command]
pub async fn join_tester_builds(app: AppHandle, code: String, on_progress: Channel<Progress>) -> Result<(), String> {
    if on() {
        return Err("This is a tester build already.".into());
    }
    let code = parse_code(&code).ok_or("That isn't a tester code. They look like WISP- and six groups of four letters and digits.")?;
    let feed = app
        .state::<UpdatesOn>()
        .0
        .then(|| tester_feed(&app))
        .flatten()
        .ok_or("This copy of Wisp doesn't update itself, so it can't switch to tester builds.")?;
    let update = self_update::updater(&app)
        .endpoints(vec![feed])
        .and_then(|builder| {
            // Whichever version this copy is, the tester build takes its place.
            builder.version_comparator(|_, _| true).build()
        })
        .map_err(|error| error.to_string())?
        .check()
        .await
        .map_err(|error| format!("Couldn't reach the tester builds: {error}"))?
        .ok_or("There's no tester build to switch to right now.")?;
    let published = update.raw_json.get("check").and_then(|check| check.as_str());
    if published.is_none() || published != check_for(&code).as_deref() {
        return Err("That tester code doesn't work any more. Ask for the current one.".into());
    }
    self_update::install(update, Some(key_for(&code)?), on_progress).await
}

/// tester.json, beside the public feed this build updates from.
fn tester_feed(app: &AppHandle) -> Option<Url> {
    let endpoint = app.config().plugins.0.get("updater")?.get("endpoints")?.get(0)?.as_str()?;
    let mut url = Url::parse(endpoint).ok()?;
    url.path_segments_mut().ok()?.pop().push("tester.json");
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_tester_build_numbers() {
        assert!(newer((0, 1, 8, "144"), (0, 1, 8, "145")));
        assert!(!newer((0, 1, 8, "145"), (0, 1, 8, "145")));
        assert!(!newer((0, 1, 8, "145"), (0, 1, 8, "99")));
        // A new version wins whatever the build numbers.
        assert!(newer((0, 1, 8, "145"), (0, 1, 9, "3")));
        assert!(!newer((0, 1, 9, "3"), (0, 1, 8, "145")));
        // A build without a number (one made before tester updates) is older than any.
        assert!(newer((0, 1, 8, ""), (0, 1, 8, "1")));
    }
}
