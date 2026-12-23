//! The switch for `wisp_core::fence`: whether a pack's mods, or a server's mods and plugins, are
//! kept away from the player's files. On by itself wherever this computer can do it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use wisp_core::fence::{self, Kept};

use crate::Paths;

/// Whose fence: an instance's or a hosted server's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Whose {
    Instance,
    Server,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FenceView {
    /// This computer can put one up. Without that there's nothing to show.
    works: bool,
    on: bool,
    /// Where links that turned up in its folder since lead, which it can't use.
    links: Vec<PathBuf>,
}

/// The folder it runs in, and where its fence's note is.
fn places(app: &AppHandle, whose: Whose, id: &str) -> Result<(PathBuf, PathBuf), String> {
    let paths = app.state::<Paths>();
    match whose {
        Whose::Instance => {
            let game = paths.instances().game_dir(id).ok_or("That instance no longer exists.")?;
            let note = fence::note_of(&game);
            Ok((game, note))
        }
        Whose::Server => {
            let dir = crate::hosting::store(&paths).dir_of(id).ok_or("That server no longer exists.")?;
            let note = fence::note_of_server(&dir);
            Ok((dir, note))
        }
    }
}

fn seen(app: &AppHandle, whose: Whose, id: &str) -> Result<FenceView, String> {
    let (dir, note) = places(app, whose, id)?;
    let kept = Kept::read(&note);
    // Before the first start behind the fence, links are the player's own (and let in then).
    let links = kept.links.as_ref().map(|known| fence::links_out(&dir).into_iter().filter(|target| !known.contains(target)).collect()).unwrap_or_default();
    Ok(FenceView { works: fence::works_here(), on: !kept.off, links })
}

#[tauri::command]
pub async fn get_fence(whose: Whose, id: String, app: AppHandle) -> Result<FenceView, String> {
    seen(&app, whose, &id)
}

/// Puts it up or takes it down, from the next start.
#[tauri::command]
pub async fn set_fence(whose: Whose, id: String, on: bool, app: AppHandle) -> Result<FenceView, String> {
    let (_, note) = places(&app, whose, &id)?;
    let kept = Kept { off: !on, ..Kept::read(&note) };
    kept.write(&note).map_err(|error| format!("Couldn't save that: {error}"))?;
    seen(&app, whose, &id)
}

/// Lets it use a folder a link in its own leads to.
#[tauri::command]
pub async fn let_fence_link(whose: Whose, id: String, folder: PathBuf, app: AppHandle) -> Result<FenceView, String> {
    let (dir, note) = places(&app, whose, &id)?;
    let mut kept = Kept::read(&note);
    // Only one that a link really leads to, wherever this came from.
    if !fence::links_out(&dir).contains(&folder) {
        return Err("Nothing in its folder leads there anymore.".into());
    }
    let links = kept.links.get_or_insert_default();
    if !links.contains(&folder) {
        links.push(folder);
    }
    kept.write(&note).map_err(|error| format!("Couldn't save that: {error}"))?;
    seen(&app, whose, &id)
}
