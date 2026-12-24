//! The Journal's album: the pictures Wisp draws of worlds for players who turned that on. The
//! window does the drawing (src/state/album.ts), as for Spectate; this finds what's to be drawn,
//! reads that world, and keeps the pictures on this computer.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use wisp_core::album::{self, Album, Due, Pictures, Source, Spot};
use wisp_core::hosting::world::WORLD;
use wisp_core::instances::Loader;
use wisp_core::journal::JournalQuery;
use wisp_core::launch::LaunchUpdate;
use wisp_core::spectate::{self, Outlook, Wanted, World};

use crate::library::{blocking, journal_changed};
use crate::{Launches, Network, Paths, SettingsState, current_settings, hosting};

/// How far a picture reaches, in blocks (src/spectate/still.ts asks for no more).
const REACH: i32 = 176;
/// The most drawn at a time; the rest comes after.
const AT_ONCE: usize = 40;
const MOST_CHUNKS: usize = 64;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The world being drawn, if one is.
#[derive(Default)]
pub struct Studio {
    open: Mutex<Option<Easel>>,
    opening: tokio::sync::Mutex<()>,
}

struct Easel {
    /// Which game and mods its blocks' looks are from: the next world with the same keeps them.
    looks: String,
    world: Arc<Mutex<World>>,
}

/// A folder for a world taken out of a restore point.
fn bench(paths: &Paths) -> PathBuf {
    paths.data.join("cache").join("album")
}

fn album_of(paths: &Paths) -> Album {
    Album::new(paths.journal().dir())
}

/// What can still be drawn, the newest first. Nothing while pictures are off or a game runs.
fn waiting(app: &AppHandle) -> Vec<Due> {
    let paths = app.state::<Paths>();
    if !current_settings(&app.state::<SettingsState>()).journal.pictures {
        return Vec::new();
    }
    let playing = app.state::<Launches>().0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).values().any(|slot| !matches!(slot.last, LaunchUpdate::Exited { .. } | LaunchUpdate::Failed { .. }));
    if playing {
        return Vec::new();
    }
    let sessions = paths.journal().list(&JournalQuery { kinds: vec!["session".into()], ..Default::default() });
    let drawn: HashSet<String> = album_of(&paths).pictures().into_iter().filter(|(_, one)| one.spot.is_some()).map(|(entry, _)| entry).collect();
    let servers: HashSet<String> = hosting::store(&paths).list().into_iter().filter(|server| server.pictures).map(|server| server.id).collect();
    let mut due = album::due(&sessions, &paths.snapshots().list(), &drawn, &servers);
    // One whose instance or world is gone can't be.
    due.retain(|one| match &one.source {
        Source::Point(_) => paths.instances().get(&one.instance_id).is_some(),
        Source::Now => paths.instances().game_dir(&one.instance_id).and_then(|dir| wisp_core::worlds::world_dir(&dir, &one.world)).is_some_and(|dir| !wisp_core::worlds::is_open(&dir)),
        Source::Server(id) => hosting::store(&paths).dir_of(id).is_some_and(|dir| dir.join(WORLD).join("level.dat").is_file()),
    });
    due
}

/// The sessions whose pictures can still be drawn.
#[tauri::command]
pub async fn album_due(app: AppHandle) -> Result<Vec<Due>, String> {
    blocking(move || {
        let mut due = waiting(&app);
        due.truncate(AT_ONCE);
        Ok(due)
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Set {
    /// The texture sheet (a PNG in base64), unless it's the one the window got last.
    sheet: Option<String>,
    size: (u32, u32),
    time: i64,
    /// Where to stand for each picture.
    spot: Option<Outlook>,
    home: Option<Outlook>,
}

/// Opens a session's world, as it was then, for drawing.
#[tauri::command]
pub async fn album_open(entry: String, app: AppHandle, studio: State<'_, Studio>) -> Result<Set, String> {
    let _one = studio.opening.lock().await;
    let one = {
        let app = app.clone();
        blocking(move || waiting(&app).into_iter().find(|one| one.entry == entry).ok_or_else(|| "There's nothing left to draw of it.".to_string())).await?
    };
    let paths = app.state::<Paths>();
    // Whose game and mods its blocks' looks come from.
    let (version, mods, player) = match &one.source {
        Source::Server(id) => {
            let (server, dir) = hosting::record_of(&app, id)?;
            (server.game_version, (server.loader != Loader::Vanilla).then(|| dir.join("mods")), None)
        }
        _ => {
            let instance = paths.instances().get(&one.instance_id).ok_or("That instance is gone.")?;
            let dir = paths.instances().game_dir(&one.instance_id).ok_or("That instance is gone.")?;
            (instance.game_version, (instance.loader != Loader::Vanilla).then(|| dir.join("mods")), None::<String>)
        }
    };
    let game = wisp_core::launch::game_jar(&app.state::<Network>().client, &paths.game_files(), &version).await.map_err(|error| error.to_string())?;
    let looks = format!("{version} {}", mods.as_ref().map(|dir| dir.display().to_string()).unwrap_or_default());
    let known = lock(&studio.open).as_ref().filter(|easel| easel.looks == looks).map(|easel| easel.world.clone());
    let album = album_of(&paths);
    let (snapshots, bench) = (paths.snapshots(), bench(&paths));
    let (folder, key) = match &one.source {
        Source::Point(_) => (bench.join("world"), format!("{}/{}", one.instance_id, one.world)),
        Source::Now => (paths.instances().game_dir(&one.instance_id).and_then(|dir| wisp_core::worlds::world_dir(&dir, &one.world)).ok_or("That world is gone.")?, format!("{}/{}", one.instance_id, one.world)),
        Source::Server(id) => (hosting::record_of(&app, id)?.1.join(WORLD), format!("servers/{id}")),
    };
    let (set, world) = blocking(move || {
        let left = one.left.clone();
        if let Source::Point(point) = &one.source {
            let _ = std::fs::remove_dir_all(&folder);
            album::take_out(&snapshots, point, &folder, left.as_slice(), REACH).map_err(|error| error.to_string())?;
        }
        let fresh = known.is_none();
        let world = match known {
            Some(world) => world,
            None => Arc::new(Mutex::new(World::open(&folder, &game, &mods.map(|dir| crate::spectate::jars(&dir)).unwrap_or_default()).map_err(|error| format!("Couldn't read the world: {error}"))?)),
        };
        let set = {
            let mut world = lock(&world);
            world.turn_to(&folder);
            let (start, time) = world.start();
            let begins = Spot { dimension: "minecraft:overworld".into(), at: start };
            let spot = left.or_else(|| album::left_at(&folder, player.as_deref())).unwrap_or_else(|| begins.clone());
            let home = album::home_of(&folder, player.as_deref()).unwrap_or(begins);
            let settled = album.view_of(&key, &home);
            let view = settled.clone().or_else(|| world.outlook(&home.dimension, home.at));
            if let (None, Some(view)) = (&settled, &view) {
                album.settle_view(&key, &home, view).map_err(|error| error.to_string())?;
            }
            let sheet = if fresh { Some(base64::engine::general_purpose::STANDARD.encode(world.sheet().map_err(|error| error.to_string())?)) } else { None };
            Set { sheet, size: world.sheet_size(), time, spot: world.outlook(&spot.dimension, spot.at), home: view }
        };
        Ok((set, world))
    })
    .await?;
    *lock(&studio.open) = Some(Easel { looks, world });
    Ok(set)
}

/// The faces of some chunks of the world being drawn, as `spectate::pack` lays them out.
#[tauri::command]
pub async fn album_chunks(dimension: String, chunks: Vec<(i32, i32)>, studio: State<'_, Studio>) -> Result<tauri::ipc::Response, String> {
    let world = lock(&studio.open).as_ref().map(|easel| easel.world.clone()).ok_or("No world is open.")?;
    let wanted: Vec<Wanted> = chunks.into_iter().take(MOST_CHUNKS).map(|(x, z)| Wanted { x, z, stamp: 0, under: None }).collect();
    blocking(move || Ok(tauri::ipc::Response::new(spectate::pack(&lock(&world).draw(&dimension, &wanted))))).await
}

/// Keeps a picture that was drawn: a JPEG in base64.
#[tauri::command]
pub async fn album_keep(entry: String, kind: String, picture: String, app: AppHandle) -> Result<(), String> {
    // Turned off while it was being drawn: then it isn't wanted.
    if !current_settings(&app.state::<SettingsState>()).journal.pictures {
        return Ok(());
    }
    let album = album_of(&app.state::<Paths>());
    blocking(move || {
        let bytes = base64::engine::general_purpose::STANDARD.decode(picture).map_err(|error| error.to_string())?;
        album.keep(&entry, &kind, &bytes).map_err(|error| error.to_string())
    })
    .await
}

/// Done drawing for now: lets go of the world, and of what was taken out for it.
#[tauri::command]
pub async fn album_close(app: AppHandle, studio: State<'_, Studio>) -> Result<(), String> {
    let _one = studio.opening.lock().await;
    *lock(&studio.open) = None;
    let bench = bench(&app.state::<Paths>());
    blocking(move || {
        let _ = std::fs::remove_dir_all(bench);
        Ok(())
    })
    .await
}

/// The pictures there are, by session, as paths in the data folder.
#[tauri::command]
pub async fn album_pictures(paths: State<'_, Paths>) -> Result<HashMap<String, Pictures>, String> {
    let (album, data) = (album_of(&paths), paths.data.clone());
    blocking(move || {
        let inside = |path: Option<PathBuf>| path.and_then(|path| path.strip_prefix(&data).ok().map(Path::to_path_buf));
        Ok(album.pictures().into_iter().map(|(entry, one)| (entry, Pictures { spot: inside(one.spot), home: inside(one.home) })).collect())
    })
    .await
}

/// One of the drawn pictures' bytes, to put it on a card that's copied.
#[tauri::command]
pub async fn album_bytes(entry: String, kind: String, paths: State<'_, Paths>) -> Result<tauri::ipc::Response, String> {
    let album = album_of(&paths);
    let bytes = blocking(move || {
        let found = album.pictures().remove(&entry).and_then(|one| if kind == "home" { one.home } else { one.spot });
        std::fs::read(found.ok_or("that picture isn't there any more")?).map_err(|error| error.to_string())
    })
    .await?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Deletes every picture Wisp drew. Screenshots are the player's own and stay.
#[tauri::command]
pub async fn album_forget(app: AppHandle) -> Result<(), String> {
    let album = album_of(&app.state::<Paths>());
    blocking(move || album.forget().map_err(|error| error.to_string())).await?;
    journal_changed(&app);
    Ok(())
}
