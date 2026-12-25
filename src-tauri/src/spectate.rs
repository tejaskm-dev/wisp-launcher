//! Spectate: a hosted server's world, shown in this window or on a linked phone, without anybody
//! joining. The world is read from what the server saved (wisp_core::spectate); while somebody
//! watches, the server is asked where its players are, quietly.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use wisp_core::hosting::process::{RunState, ServerProcess};
use wisp_core::hosting::rcon::Rcon;
use wisp_core::hosting::world::WORLD;
use wisp_core::instances::Loader;
use wisp_core::spectate::live::{Live, Player};
use wisp_core::spectate::{self, Change, Wanted, World};

use crate::library::blocking;
use crate::{Network, Paths, hosting};

/// Nobody has asked where players are for this long: nobody is watching.
const LOOKED_AWAY: Duration = Duration::from_secs(4);
/// The world stays read this long after that, for whoever comes back to it.
const KEPT: Duration = Duration::from_secs(90);
/// The most chunks in one ask.
const MOST: usize = 256;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
pub struct Spectate {
    watched: Mutex<HashMap<String, Watched>>,
    /// One world opened at a time.
    opening: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
struct Watched {
    world: Arc<Mutex<World>>,
    live: Arc<Mutex<Live>>,
    looked: Arc<Mutex<Instant>>,
    /// How many times the world was written out for whoever watches.
    saves: Arc<AtomicU32>,
    /// Its files are being copied, so nothing's written meanwhile.
    held: Arc<AtomicBool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// The texture sheet: a PNG in base64.
    sheet: String,
    size: (u32, u32),
    places: Vec<String>,
    start: [i32; 3],
    time: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Seen {
    #[serde(flatten)]
    player: Player,
    /// Under the ground, so what's down there is drawn too.
    under: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Now {
    players: Vec<Seen>,
    /// The time of day, while the server says it.
    time: Option<i64>,
    running: bool,
    /// Goes up when the server has written out what changed.
    saves: u32,
    changes: Vec<Change>,
}

/// Opens a server's world to look at. The first time, this gets the game's own file if this
/// computer hasn't played that version yet: the blocks' looks are in it.
#[tauri::command]
pub async fn spectate_open(id: String, dimension: String, app: AppHandle) -> Result<Opened, String> {
    let state = app.state::<Spectate>();
    let _one = state.opening.lock().await;
    let known = lock(&state.watched).get(&id).cloned();
    let watched = match known {
        Some(watched) => watched,
        None => {
            let (server, dir) = hosting::record_of(&app, &id)?;
            let folder = dir.join(WORLD);
            if !folder.join("level.dat").is_file() {
                return Err("This server has no world yet. Start it once, then have a look.".into());
            }
            let files = app.state::<Paths>().game_files();
            let game = wisp_core::launch::game_jar(&app.state::<Network>().client, &files, &server.game_version).await.map_err(|error| format!("Couldn't get Minecraft {}'s blocks: {error}", server.game_version))?;
            let modded = server.loader != Loader::Vanilla;
            let world = blocking(move || {
                let mods = if modded { jars(&dir.join("mods")) } else { Vec::new() };
                World::open(&folder, &game, &mods).map_err(|error| format!("Couldn't read the world: {error}"))
            })
            .await?;
            let watched = Watched { world: Arc::new(Mutex::new(world)), live: Arc::default(), looked: Arc::new(Mutex::new(Instant::now())), saves: Arc::default(), held: Arc::default() };
            lock(&state.watched).insert(id.clone(), watched.clone());
            tauri::async_runtime::spawn(ask_around(app.clone(), id.clone(), watched.clone()));
            watched
        }
    };
    *lock(&watched.looked) = Instant::now();
    blocking(move || {
        let mut world = lock(&watched.world);
        let (_, time) = world.start();
        let start = world.begin(&dimension);
        let sheet = world.sheet().map_err(|error| error.to_string())?;
        Ok(Opened { sheet: base64::engine::general_purpose::STANDARD.encode(sheet), size: world.sheet_size(), places: world.dimensions(), start, time })
    })
    .await
}

pub(crate) fn jars(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut jars: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|kind| kind == "jar")).collect();
    jars.sort();
    jars
}

async fn drawn(id: &str, dimension: String, chunks: Vec<Vec<i64>>, app: &AppHandle) -> Result<Vec<u8>, String> {
    let watched = lock(&app.state::<Spectate>().watched).get(id).cloned().ok_or("This server isn't being watched anymore.")?;
    let wanted: Vec<Wanted> = chunks
        .iter()
        .take(MOST)
        .filter_map(|one| Some(Wanted { x: i32::try_from(*one.first()?).ok()?, z: i32::try_from(*one.get(1)?).ok()?, stamp: u32::try_from(*one.get(2)?).ok()?, under: one.get(3).zip(one.get(4)).map(|(from, to)| (*from as i32, *to as i32)) }))
        .collect();
    blocking(move || Ok(spectate::pack(&lock(&watched.world).draw(&dimension, &wanted)))).await
}

/// The faces of some chunks, as `spectate::pack` lays them out. Each is asked for by where it is
/// and the stamp of what's there already.
#[tauri::command]
pub async fn spectate_chunks(id: String, dimension: String, chunks: Vec<Vec<i64>>, app: AppHandle) -> Result<tauri::ipc::Response, String> {
    drawn(&id, dimension, chunks, &app).await.map(tauri::ipc::Response::new)
}

/// The same for a phone: squeezed, and as text.
pub async fn chunks_for_phone(id: String, dimension: String, chunks: Vec<Vec<i64>>, app: AppHandle) -> Result<Value, String> {
    let packed = drawn(&id, dimension, chunks, &app).await?;
    let data = blocking(move || spectate::squeeze(&packed).map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes)).map_err(|error| error.to_string())).await?;
    Ok(json!({ "data": data }))
}

/// Where everyone is right now.
#[tauri::command]
pub async fn spectate_now(id: String, app: AppHandle) -> Result<Now, String> {
    let watched = lock(&app.state::<Spectate>().watched).get(&id).cloned().ok_or("This server isn't being watched anymore.")?;
    *lock(&watched.looked) = Instant::now();
    let process = running(&app, &id);
    let on = process.as_ref().map(|process| process.players()).unwrap_or_default();
    blocking(move || {
        let (players, time) = {
            let mut live = lock(&watched.live);
            (live.players(&on), live.time)
        };
        // Drawing may hold the world for a moment: how it is under the ground can wait.
        let mut world = watched.world.try_lock().ok();
        let players = players
            .into_iter()
            .map(|player| {
                let [x, y, z] = player.at.map(|at| at.floor() as i32);
                let under = player.dimension == "minecraft:overworld" && world.as_mut().and_then(|world| world.ground(&player.dimension, x, z)).is_some_and(|ground| y + 2 < ground);
                Seen { player, under }
            })
            .collect();
        let changes = world.map(|world| world.changes()).unwrap_or_default();
        Ok(Now { players, time, running: process.is_some(), saves: watched.saves.load(Ordering::Relaxed), changes })
    })
    .await
}

fn running(app: &AppHandle, id: &str) -> Option<Arc<ServerProcess>> {
    hosting::process_of(app, id).filter(|process| process.state() == RunState::Running)
}

/// Has the server write out what changed, again and again while somebody watches players who are
/// up to something. It never takes more than about a tenth of the server's time: the longer one
/// takes, the longer until the next.
async fn keep_writing(dir: std::path::PathBuf, process: Arc<ServerProcess>, watched: Watched) {
    let Ok(mut rcon) = Rcon::to(&dir).await else { return };
    let mut last = Instant::now();
    while process.state() == RunState::Running {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let idle = !lock(&watched.live).moving() && last.elapsed() < Duration::from_secs(5);
        if idle || process.players().is_empty() || lock(&watched.looked).elapsed() > LOOKED_AWAY || watched.held.load(Ordering::SeqCst) {
            continue;
        }
        let begun = Instant::now();
        if rcon.run("save-all flush").await.is_err() {
            return;
        }
        watched.saves.fetch_add(1, Ordering::Relaxed);
        last = Instant::now();
        tokio::time::sleep((begun.elapsed() * 9).clamp(Duration::from_millis(250), Duration::from_secs(20))).await;
    }
}

/// While its files are copied, a watched world isn't written to by Wisp's asking.
pub fn hold(app: &AppHandle, id: &str, held: bool) {
    if let Some(watched) = lock(&app.state::<Spectate>().watched).get(id) {
        watched.held.store(held, Ordering::SeqCst);
    }
}

/// Asks the server where its players are for as long as somebody watches, then lets go of the
/// world.
async fn ask_around(app: AppHandle, id: String, watched: Watched) {
    let mut listening: Option<Arc<ServerProcess>> = None;
    let mut turn = 0u32;
    // The quick way to ask, where the server has it. Without it, the console is asked.
    let mut quick: Option<Rcon> = None;
    let mut tries = 0u32;
    let mut saving: Option<tauri::async_runtime::JoinHandle<()>> = None;
    loop {
        let crowd = listening.as_ref().map_or(0, |process| process.players().len() as u64);
        tokio::time::sleep(Duration::from_millis(if quick.is_some() { 80 + 10 * crowd.min(40) } else { 500 })).await;
        let away = lock(&watched.looked).elapsed();
        if away > KEPT {
            break;
        }
        let process = if away < LOOKED_AWAY { running(&app, &id) } else { None };
        // Whose console it hears: this start of the server's, and nobody's once nobody watches.
        let same = match (&listening, &process) {
            (Some(old), Some(new)) => Arc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        if !same {
            if let Some(old) = listening.take() {
                // The last answers are still on their way.
                tokio::time::sleep(Duration::from_millis(400)).await;
                old.listen(None);
            }
            if let Some(new) = &process {
                let live = watched.live.clone();
                new.listen(Some(Arc::new(move |line| lock(&live).hear(line))));
                turn = 0;
            }
            listening = process.clone();
            quick = None;
            tries = 0;
            if let Some(old) = saving.take() {
                old.abort();
            }
        }
        let Some(process) = process else { continue };
        if quick.is_none()
            && tries < 5
            && let Ok((_, dir)) = hosting::record_of(&app, &id)
        {
            tries += 1;
            quick = Rcon::to(&dir).await.ok();
            if quick.is_some() && saving.as_ref().is_none_or(|saving| saving.inner().is_finished()) {
                saving = Some(tauri::async_runtime::spawn(keep_writing(dir, process.clone(), watched.clone())));
            }
        }
        if let Some(rcon) = &mut quick {
            if process.players().is_empty() && !turn.is_multiple_of(40) {
                turn = turn.wrapping_add(1);
                continue;
            }
            let ask = lock(&watched.live).ask_often(turn);
            let mut lost = false;
            for command in ask {
                match rcon.run(command).await {
                    Ok(answer) => lock(&watched.live).hear_all(&answer),
                    Err(_) => {
                        lost = true;
                        break;
                    }
                }
            }
            if lost {
                quick = None;
            } else {
                lock(&watched.live).step();
                tries = 0;
            }
            turn = turn.wrapping_add(1);
            continue;
        }
        // What the last time's questions were answered with.
        lock(&watched.live).step();
        let ask = lock(&watched.live).ask(turn, !process.players().is_empty());
        if !ask.is_empty() {
            let _ = process.ask(&ask).await;
        }
        turn = turn.wrapping_add(1);
    }
    if let Some(saving) = saving {
        saving.abort();
    }
    if let Some(process) = listening {
        process.listen(None);
    }
    lock(&app.state::<Spectate>().watched).remove(&id);
}

/// A player's skin, for whoever is being watched: theirs from Wisp if they're a friend or this
/// computer's player, else the one Mojang has for the name.
#[tauri::command]
pub async fn spectate_skin(name: String, app: AppHandle) -> Result<Option<Value>, String> {
    let plain = !name.is_empty() && name.len() <= 16 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !plain {
        return Ok(None);
    }
    // Worn in Wisp by this computer's player, or by a friend who's on.
    let here = {
        let data = &app.state::<Paths>().data;
        let own = app.state::<Paths>().accounts().active().filter(|account| account.name == name).and_then(|_| crate::worn_skin(data));
        own.or_else(|| {
            let guests = app.state::<crate::SkinServerState>().1.clone();
            let guests = guests.read().unwrap_or_else(|poisoned| poisoned.into_inner());
            guests.values().find(|guest| guest.name == name).and_then(|guest| guest.skin.clone())
        })
    };
    if let Some(skin) = here {
        return Ok(Some(json!({ "png": base64::engine::general_purpose::STANDARD.encode(skin.png), "model": if skin.slim { "slim" } else { "classic" } })));
    }
    static ASKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let missing = |name: &str| lock(&ASKED).as_ref().is_some_and(|names| names.contains(name));
    if missing(&name) {
        return Ok(None);
    }
    match wisp_core::skins::fetch_player_skin(&app.state::<Network>().client, &name).await {
        Ok(skin) => Ok(Some(json!({ "png": skin.png, "model": skin.model }))),
        Err(_) => {
            lock(&ASKED).get_or_insert_default().insert(name);
            Ok(None)
        }
    }
}
