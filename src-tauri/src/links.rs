//! Invite links from outside Wisp (`wisp://invite/<code>`, see `wisp_core::invites`): the system
//! opens Wisp with them, and the window asks for the code once it's there to show it. Nothing
//! happens by itself: a link opens a window that says who or what it is, with a button.

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_deep_link::DeepLinkExt;

use crate::{SyncMutex, away, logs};

const EVENT: &str = "invite";

/// The code of the last invite opened, until the window takes it.
#[derive(Default)]
pub struct Invited(SyncMutex<Option<String>>);

impl Invited {
    /// Keeps this one, handing back the one from before.
    fn put(&self, code: Option<String>) -> Option<String> {
        std::mem::replace(&mut *self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), code)
    }
}

/// Listens for links, and takes the one Wisp was started with.
pub fn start(app: &AppHandle) {
    // An AppImage has no installer to tell the system about its links, so it says so itself.
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPIMAGE").is_some() {
        let app = app.clone();
        std::thread::spawn(move || {
            if let Err(error) = app.deep_link().register_all() {
                logs::detail(wisp_core::applog::Category::Startup, "links", &format!("Couldn't register invite links: {error}"));
            }
        });
    }
    if let Ok(Some(links)) = app.deep_link().get_current() {
        keep(app, links.iter().map(|link| link.as_str()));
    }
    let handle = app.clone();
    app.deep_link().on_open_url(move |event| {
        let links = event.urls();
        if keep(&handle, links.iter().map(|link| link.as_str())) {
            away::bring_up(&handle);
            let _ = handle.emit(EVENT, ());
        }
    });
}

/// Keeps the invite among these links for the window, if there is one.
fn keep<'a>(app: &AppHandle, links: impl Iterator<Item = &'a str>) -> bool {
    let Some(code) = links.filter_map(wisp_core::invites::read).next() else {
        return false;
    };
    logs::detail(wisp_core::applog::Category::Startup, "links", "Opened with an invite link");
    app.state::<Invited>().put(Some(code));
    true
}

/// The invite waiting to be shown, once.
#[tauri::command]
pub fn take_invite(invited: State<'_, Invited>) -> Option<String> {
    invited.put(None)
}
