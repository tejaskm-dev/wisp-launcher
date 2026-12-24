//! Phones, tablets and Windows' own Minecraft on a hosted server, as one switch (see
//! `wisp_core::hosting::phones`): what they come in through goes in the server, playit gives them
//! an address, and both are put right again each time the server starts.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use wisp_core::hosting::HostedServer;
use wisp_core::hosting::gamertags::{self, Door, Found};
use wisp_core::hosting::phones::{self, Phones, Said, Versions, Waiting, Way};
use wisp_core::hosting::players::{self, List};
use wisp_core::hosting::process::{ConsoleLine, ServerProcess};
use wisp_core::launch::LaunchUpdate;
use wisp_core::netlog::Level;
use wisp_core::tunnel;

use super::{Change, GONE, HostedView, Hosting, STOP_FIRST, emit, forget_removal, is_live, list_name, lock, netlog, now_ms, process_of, remember_removal, store, view};
use crate::{Network, Paths};

/// How a server's phones are doing while it runs.
#[derive(Default)]
pub(super) struct Running {
    /// Geyser said it takes them.
    ready: bool,
    /// The server turned it off as it started.
    broken: bool,
    /// The router's openings (TCP and UDP), when they come in that way.
    openings: Vec<Arc<tunnel::upnp::Mapping>>,
    /// Phone players seen at the door this run, by name, and their UUIDs.
    seen: HashMap<String, String>,
    /// The whitelist just turned somebody away; the next line says who.
    refused: bool,
    /// Phone players it turned away, latest last.
    knocks: Vec<String>,
}

/// More than this many at the door are somebody making a nuisance of themselves.
const MOST_KNOCKS: usize = 5;

/// What the server's page says about phones.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneView {
    /// What players type, from anywhere.
    host: Option<String>,
    port: u16,
    /// The same on this network.
    lan_host: Option<String>,
    lan_port: u16,
    /// "stopped", "restart" (it runs from before phones were turned on), "starting", "ready" or
    /// "broken" (Geyser doesn't run on this version yet).
    state: &'static str,
    /// Why they can't come in from anywhere.
    problem: Option<String>,
    /// Phone players the whitelist turned away, by their name on the server.
    knocks: Vec<String>,
}

/// How phones reach a server, as it's set up now.
fn by_playit(app: &AppHandle, server: &HostedServer) -> bool {
    crate::playit::keeps_addresses(app) && !server.playit_off
}

pub(super) fn seen(app: &AppHandle, server: &HostedServer, live: Option<&super::Live>, problem: Option<String>) -> Option<PhoneView> {
    let phones = server.phones.as_ref()?;
    let running = live.map(|live| live.phones.as_ref());
    let outside = if by_playit(app, server) {
        phones.host.clone().map(|host| (host, phones::DEFAULT_PORT))
    } else {
        running.flatten().and_then(|running| running.openings.first()).map(|opening| (opening.external().ip().to_string(), opening.external().port()))
    };
    let (host, port) = outside.map_or((None, phones::DEFAULT_PORT), |(host, port)| (Some(host), port));
    Some(PhoneView {
        host,
        port,
        lan_host: tunnel::lan_address().map(|ip| ip.to_string()),
        lan_port: phones.port,
        state: match running {
            None => "stopped",
            Some(None) => "restart",
            Some(Some(running)) if running.ready => "ready",
            Some(Some(running)) if running.broken => "broken",
            Some(Some(_)) => "starting",
        },
        problem,
        knocks: running.flatten().map(|running| running.knocks.clone()).unwrap_or_default(),
    })
}

/// Where phones come in from anywhere, while they can ("host:port").
pub(super) fn address(app: &AppHandle, server: &HostedServer) -> Option<String> {
    let seen = seen(app, server, lock(&app.state::<Hosting>().live).get(&server.id), None)?;
    seen.host.filter(|_| seen.state == "ready").map(|host| format!("{host}:{}", seen.port))
}

fn set_problem(app: &AppHandle, id: &str, problem: Option<String>) {
    let hosting = app.state::<Hosting>();
    let mut problems = lock(&hosting.phone_problems);
    match problem {
        Some(problem) => problems.insert(id.to_string(), problem),
        None => problems.remove(id),
    };
}

/// Whether nothing on this computer has a port, over TCP and UDP (phones need both).
fn free(port: u16) -> bool {
    let at = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    TcpListener::bind(at).is_ok() && UdpSocket::bind(at).is_ok()
}

/// A port for its phones: the one it has if that's still free, else the next that is.
fn port_for(app: &AppHandle, id: &str, now: Option<u16>) -> u16 {
    if let Some(port) = now.filter(|port| free(*port)) {
        return port;
    }
    let mut taken: Vec<u16> = store(&app.state::<Paths>()).list().into_iter().filter(|other| other.id != id).filter_map(|other| other.phones.map(|phones| phones.port)).collect();
    loop {
        let port = phones::pick_port(&taken);
        if taken.contains(&port) || free(port) {
            return port;
        }
        taken.push(port);
    }
}

/// Its playit tunnel (made, or pointed where Geyser listens) and Geyser's settings to match.
async fn connect(app: &AppHandle, id: &str, server: &HostedServer, phones: &mut Phones) -> Result<(), String> {
    let dir = store(&app.state::<Paths>()).dir_of(id).ok_or(GONE)?;
    let mut token = None;
    let way = if by_playit(app, server) {
        match crate::playit::keep_phone_tunnel(app, phones.tunnel.as_deref(), &server.name, phones.port).await {
            Ok(tunnel) => {
                if phones.host.as_deref() != Some(tunnel.host.as_str()) {
                    netlog(app, Some(id), Level::Info, "phones", &format!("Phones come in at {}, port {} (playit), to port {} here.", tunnel.host, phones::DEFAULT_PORT, phones.port));
                }
                phones.tunnel = Some(tunnel.id);
                phones.host = Some(tunnel.host);
                token = Some(tunnel.token);
                set_problem(app, id, None);
            }
            Err(problem) => {
                netlog(app, Some(id), Level::Problem, "phones", &format!("Couldn't get phones a playit address: {problem}"));
                set_problem(app, id, Some(problem));
            }
        }
        // Without a tunnel yet there's nobody for Geyser to answer as: this network only.
        if phones.tunnel.is_some() { Way::Playit(token.as_deref()) } else { Way::Here }
    } else {
        set_problem(app, id, None);
        if server.open_port { Way::Router } else { Way::Here }
    };
    phones::write_config(server, &dir, phones.port, way).map_err(|error| format!("Couldn't write Geyser's settings: {error}"))?;
    Ok(())
}

/// The Minecraft versions Geyser takes phones to, as last asked, and when that was.
static VERSIONS: Mutex<(i64, Option<Versions>)> = Mutex::new((0, None));
const ASK_AGAIN_MS: i64 = 6 * 60 * 60 * 1000;

/// What phones need to join a server, in words, and whether they could now. Geyser's versions
/// are asked for behind it, and the page hears when they're in.
pub(super) fn needs(app: &AppHandle, server: &HostedServer) -> (String, bool) {
    let known = {
        let mut kept = lock(&VERSIONS);
        if now_ms() - kept.0 > ASK_AGAIN_MS && phones::cannot(server).is_none() {
            kept.0 = now_ms();
            let (app, id) = (app.clone(), server.id.clone());
            tauri::async_runtime::spawn(async move {
                match phones::versions(&app.state::<Network>().client).await {
                    Ok(versions) => {
                        lock(&VERSIONS).1 = Some(versions);
                        emit(&app, &id, Change::Changed);
                    }
                    // In a minute, rather than in hours.
                    Err(_) => lock(&VERSIONS).0 = now_ms() - ASK_AGAIN_MS + 60_000,
                }
            });
        }
        kept.1.clone()
    };
    let fits = known.as_ref().is_none_or(|versions| phones::fits(server, versions));
    (phones::needs(server, known.as_ref()), fits)
}

/// The newest Minecraft version phones can join servers on now, for making a new one.
#[tauri::command]
pub async fn get_phones_version(app: AppHandle) -> Result<String, String> {
    let kept = lock(&VERSIONS).clone();
    if let (at, Some(versions)) = kept
        && now_ms() - at <= ASK_AGAIN_MS
    {
        return Ok(versions.geysers);
    }
    let versions = phones::versions(&app.state::<Network>().client).await?;
    *lock(&VERSIONS) = (now_ms(), Some(versions.clone()));
    Ok(versions.geysers)
}

/// The mods that would keep phones out, so turning them on can say so first.
#[tauri::command]
pub async fn check_phones(id: String, app: AppHandle) -> Result<Vec<String>, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    Ok(phones::mods_phones_lack(&app.state::<Network>().client, &server, &dir).await)
}

/// Lets phones in, or not any more.
#[tauri::command]
pub async fn set_phones(id: String, on: bool, app: AppHandle) -> Result<HostedView, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    if on {
        if let Some(why) = phones::cannot(&server) {
            return Err(why);
        }
        let mut phones = server.phones.clone().unwrap_or_default();
        phones.port = port_for(&app, &id, Some(phones.port).filter(|port| *port != 0));
        let came = phones::install(&app.state::<Network>().downloads, &server, &dir, &mut phones).await?;
        phones.checked = now_ms();
        if !came.is_empty() {
            netlog(&app, Some(&id), Level::Info, "phones", &format!("Added {} so phones can join.", came.join(", ")));
        }
        phones::let_them_talk(&dir, &mut phones, true).map_err(|error| format!("Couldn't change the server's settings: {error}"))?;
        connect(&app, &id, &server, &mut phones).await?;
        store.update(&id, |server| server.phones = Some(phones)).map_err(|error| error.to_string())?;
    } else if let Some(mut phones) = server.phones.clone() {
        if is_live(&app, &id) {
            return Err(STOP_FIRST.into());
        }
        phones::remove(&server, &dir, &phones).map_err(|error| format!("Couldn't take Geyser out: {error}"))?;
        let _ = phones::let_them_talk(&dir, &mut phones, false);
        if let Some(tunnel) = &phones.tunnel {
            let _ = crate::playit::drop_tunnel(&app, tunnel).await;
        }
        set_problem(&app, &id, None);
        store.update(&id, |server| server.phones = None).map_err(|error| error.to_string())?;
    }
    emit(&app, &id, Change::Changed);
    Ok(view(&app, store.get(&id).ok_or(GONE)?))
}

/// The codes to scan with a phone.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneCodes {
    /// Joins straight away: for iPhones and iPads, where Minecraft can't add servers from a link.
    play: phones::Code,
    /// Adds the server to Minecraft's list: for Android and Windows.
    add: phones::Code,
}

/// The codes to scan with a phone, for where it can join from now.
#[tauri::command]
pub async fn get_phone_code(id: String, app: AppHandle) -> Result<Option<PhoneCodes>, String> {
    let view = view(&app, store(&app.state::<Paths>()).get(&id).ok_or(GONE)?);
    let Some(seen) = &view.phone_play else {
        return Ok(None);
    };
    let at = seen.host.as_deref().map(|host| (host, seen.port)).or(seen.lan_host.as_deref().map(|host| (host, seen.lan_port)));
    Ok(at.and_then(|(host, port)| Some(PhoneCodes { play: phones::code(&phones::play_link(host, port))?, add: phones::code(&phones::join_link(&view.server.name, host, port))? })))
}

/// Before the server starts: newer builds every few hours (phones update themselves and leave an
/// old Geyser behind), a free port, its tunnel, and the settings to match. None of it stops the
/// server from starting.
pub(super) async fn before_start(app: &AppHandle, id: &str) {
    let store = store(&app.state::<Paths>());
    let (Some(server), Some(dir)) = (store.get(id), store.dir_of(id)) else {
        return;
    };
    let Some(mut phones) = server.phones.clone() else {
        return;
    };
    if phones::cannot(&server).is_some() {
        // It became a kind of server phones can't join.
        return;
    }
    let now = now_ms();
    let gone = !phones.files.is_empty() && phones.files.iter().any(|file| wisp_core::hosting::content::path_of(&server, &dir, file).is_none());
    if gone || phones::due(&phones, now) {
        emit(app, id, Change::Progress { update: LaunchUpdate::Fixing { message: "Getting it ready for phones…".into() } });
        let network = app.state::<Network>();
        match tokio::time::timeout(Duration::from_secs(90), phones::install(&network.downloads, &server, &dir, &mut phones)).await {
            Ok(Ok(came)) => {
                phones.checked = now;
                if !came.is_empty() {
                    netlog(app, Some(id), Level::Info, "phones", &format!("Updated {} so phones can still join.", came.join(", ")));
                }
            }
            failed => {
                let why = match failed {
                    Ok(Err(problem)) => problem,
                    _ => "it took too long".into(),
                };
                netlog(app, Some(id), Level::Warn, "phones", &format!("Couldn't look for a newer Geyser ({why}). Starting with the one that's here."));
            }
        }
    }
    let port = port_for(app, id, Some(phones.port));
    if port != phones.port {
        netlog(app, Some(id), Level::Info, "phones", &format!("Port {} is taken on this computer, so phones come in on {port}.", phones.port));
        phones.port = port;
    }
    match tokio::time::timeout(Duration::from_secs(15), connect(app, id, &server, &mut phones)).await {
        Ok(Ok(())) => {}
        Ok(Err(problem)) => netlog(app, Some(id), Level::Warn, "phones", &problem),
        Err(_) => netlog(app, Some(id), Level::Warn, "phones", "playit is slow to answer about phones. Starting with the address they had."),
    }
    phones::forget_older_tunnel(&server, &dir);
    phones::forget_skins(&server, &dir);
    if let Err(problem) = phones::show_skins(&server, &dir, super::signs_in_through_wisp()) {
        netlog(app, Some(id), Level::Warn, "phones", &format!("Couldn't set Geyser up to show skins, so phones see plain ones: {problem}"));
    }
    let _ = store.update(id, |server| server.phones = Some(phones));
    if let Some(live) = lock(&app.state::<Hosting>().live).get_mut(id) {
        live.phones = Some(Running::default());
    }
}

/// Asks the router to let phones in, on servers that open their own port there.
pub(super) async fn open_ports(app: &AppHandle, id: &str) {
    let Some(server) = store(&app.state::<Paths>()).get(id) else {
        return;
    };
    let Some(phones) = server.phones.as_ref().filter(|_| server.open_port && !by_playit(app, &server)) else {
        return;
    };
    let Some(lan) = tunnel::lan_address() else {
        return;
    };
    let here = SocketAddr::new(lan.into(), phones.port);
    let mut openings = Vec::new();
    for protocol in [tunnel::upnp::Protocol::TCP, tunnel::upnp::Protocol::UDP] {
        if let Some(opening) = tunnel::upnp::map(protocol, here, "Wisp server (phones)").await {
            openings.push(Arc::new(opening));
        }
    }
    // Both, on the same port: phones are told one.
    let both = openings.len() == 2 && openings[0].external().port() == openings[1].external().port();
    if !both {
        for opening in &openings {
            opening.remove().await;
        }
        netlog(app, Some(id), Level::Warn, "phones", &format!("The router didn't open port {} for phones: they can join on this network only.", phones.port));
        set_problem(app, id, Some("Your router didn't let phones in, so they can join on this network only.".into()));
        emit(app, id, Change::Changed);
        return;
    }
    netlog(app, Some(id), Level::Info, "phones", &format!("The router lets phones in at {}.", openings[0].external()));
    let renewing = {
        let openings = openings.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(tunnel::upnp::LEASE / 2).await;
                for opening in &openings {
                    opening.renew().await;
                }
            }
        })
    };
    let kept = {
        let hosting = app.state::<Hosting>();
        let mut live = lock(&hosting.live);
        match live.get_mut(id) {
            Some(entry) => {
                entry.phones.get_or_insert_default().openings = openings.clone();
                entry.tasks.push(renewing);
                true
            }
            None => {
                renewing.abort();
                false
            }
        }
    };
    if !kept {
        for opening in &openings {
            opening.remove().await;
        }
    }
    emit(app, id, Change::Changed);
}

/// A player's skin is about to be shown to a server here: the ones phones can join need it by
/// their side, since Geyser can't fetch it from Wisp.
pub(crate) fn skin_shown(app: &AppHandle, address: &str, png: &[u8]) {
    let running: Vec<String> = lock(&app.state::<Hosting>().live).iter().filter(|(_, live)| live.phones.is_some()).map(|(id, _)| id.clone()).collect();
    if running.is_empty() {
        return;
    }
    let store = store(&app.state::<Paths>());
    for id in running {
        let (Some(server), Some(dir)) = (store.get(&id), store.dir_of(&id)) else { continue };
        if let Err(problem) = phones::give_skin(&server, &dir, address, png) {
            netlog(app, Some(&id), Level::Warn, "phones", &format!("Couldn't give Geyser a player's skin, so phones see a plain one: {problem}"));
        }
    }
}

/// The server stopped: the router's openings go.
pub(super) async fn ended(running: Option<Running>) {
    for opening in running.map(|running| running.openings).unwrap_or_default() {
        opening.remove().await;
    }
}

/// What Geyser and Floodgate say in the console: whether phones can join yet and from where, and
/// who the whitelist turned away.
pub(super) fn console(app: &AppHandle, id: &str, lines: &[ConsoleLine]) {
    let mut changed = false;
    for line in lines {
        if let Some(door) = gamertags::door(&line.text) {
            changed |= at_the_door(app, id, door);
        } else if let Some(said) = phones::read_line(&line.text) {
            changed = true;
            geyser_said(app, id, said);
        }
    }
    if changed {
        emit(app, id, Change::Changed);
    }
}

fn geyser_said(app: &AppHandle, id: &str, said: Said) {
    match said {
        Said::Ready => {
            let hosting = app.state::<Hosting>();
            if let Some(phones) = lock(&hosting.live).get_mut(id).and_then(|live| live.phones.as_mut()) {
                phones.ready = true;
            }
            netlog(app, Some(id), Level::Info, "phones", "Geyser is up: phones can join.");
            // Friends on phones get the way in with it.
            crate::social::announce_soon(app);
        }
        Said::Registered => {
            netlog(app, Some(id), Level::Info, "phones", "playit answers for this server: phones can join from anywhere.");
            set_problem(app, id, None);
        }
        Said::Broken => {
            if let Some(phones) = lock(&app.state::<Hosting>().live).get_mut(id).and_then(|live| live.phones.as_mut()) {
                phones.broken = true;
            }
            // The next start looks for a newer one, however lately this one came.
            let version = store(&app.state::<Paths>())
                .update(id, |server| {
                    if let Some(phones) = &mut server.phones {
                        phones.checked = 0;
                    }
                })
                .map(|server| server.game_version)
                .unwrap_or_default();
            netlog(app, Some(id), Level::Problem, "phones", &format!("The server turned Geyser off as it started: it doesn't run on Minecraft {version} yet."));
            set_problem(app, id, Some(format!("Geyser, which lets phones in, doesn't run on Minecraft {version} yet. Wisp looks for a newer one each time the server starts.")));
        }
        Said::NotRegistered => {
            netlog(app, Some(id), Level::Problem, "phones", "playit didn't take this server's phone address, so phones can join on this network only.");
            set_problem(app, id, Some("playit isn't answering for phones right now, so they can join on this network only.".into()));
        }
    }
}

// ── Phone players on the server's lists ──

/// Someone on a phone came to the door. True when the page has something new to show.
fn at_the_door(app: &AppHandle, id: &str, door: Door) -> bool {
    let hosting = app.state::<Hosting>();
    let turned_away = {
        let mut live = lock(&hosting.live);
        let Some(running) = live.get_mut(id).and_then(|live| live.phones.as_mut()) else {
            return false;
        };
        match door {
            Door::Seen { name, uuid } => {
                if running.seen.len() < 500 {
                    running.seen.insert(name, uuid);
                }
                return false;
            }
            Door::Refused => {
                running.refused = true;
                return false;
            }
            Door::Gone(name) if std::mem::take(&mut running.refused) => name,
            Door::Gone(_) => return false,
        }
    };
    let expected = waiting(app, id).iter().any(|waiting| waiting.list == List::Whitelist && waiting.name.eq_ignore_ascii_case(&turned_away));
    if expected {
        // Now the server knows who they are.
        let (app, id) = (app.clone(), id.to_string());
        tauri::async_runtime::spawn(async move {
            if matches!(set_player(&app, &id, List::Whitelist, &turned_away, true).await, Ok(Put::Done)) {
                emit(&app, &id, Change::Fixed { message: format!("{} is on the whitelist now. Ask them to join once more.", gamertag_of(&turned_away)) });
            } else {
                knocked(&app, &id, &turned_away);
                emit(&app, &id, Change::Changed);
            }
        });
        return false;
    }
    knocked(app, id, &turned_away);
    netlog(app, Some(id), Level::Info, "phones", &format!("{turned_away} tried to join on a phone, and isn't on the whitelist."));
    true
}

fn knocked(app: &AppHandle, id: &str, name: &str) {
    if let Some(running) = lock(&app.state::<Hosting>().live).get_mut(id).and_then(|live| live.phones.as_mut()) {
        running.knocks.retain(|knock| !knock.eq_ignore_ascii_case(name));
        running.knocks.push(name.to_string());
        let over = running.knocks.len().saturating_sub(MOST_KNOCKS);
        running.knocks.drain(..over);
    }
}

/// A phone player's gamertag, from their name on the server.
fn gamertag_of(name: &str) -> String {
    gamertags::clean(name).unwrap_or_else(|| name.to_string())
}

/// Phone players to be put on a list once the server knows who they are.
pub(super) fn waiting(app: &AppHandle, id: &str) -> Vec<Waiting> {
    store(&app.state::<Paths>()).get(id).and_then(|server| server.phones).map(|phones| phones.waiting).unwrap_or_default()
}

fn stop_waiting(app: &AppHandle, id: &str, list: List, name: &str) {
    let ours = |waiting: &Waiting| waiting.list == list && waiting.name.eq_ignore_ascii_case(name);
    if waiting(app, id).iter().any(ours) {
        let _ = store(&app.state::<Paths>()).update(id, |server| {
            if let Some(phones) = &mut server.phones {
                phones.waiting.retain(|waiting| !ours(waiting));
            }
        });
    }
}

/// A phone player's UUID, when it's known here: they were at the door, or the server's own files
/// have it.
pub(super) fn known_uuid(app: &AppHandle, id: &str, dir: &Path, name: &str) -> Option<String> {
    seen_uuid(app, id, name).or_else(|| gamertags::known(dir, name))
}

fn seen_uuid(app: &AppHandle, id: &str, name: &str) -> Option<String> {
    let hosting = app.state::<Hosting>();
    let live = lock(&hosting.live);
    let running = live.get(id)?.phones.as_ref()?;
    running.seen.iter().find(|(seen, _)| seen.eq_ignore_ascii_case(name)).map(|(_, uuid)| uuid.clone())
}

/// Whether the whitelist turned them away this run, and they haven't been let in since.
fn at_door(app: &AppHandle, id: &str, name: &str) -> bool {
    lock(&app.state::<Hosting>().live).get(id).and_then(|live| live.phones.as_ref()).is_some_and(|running| running.knocks.iter().any(|knock| knock.eq_ignore_ascii_case(name)))
}

/// The same, or as looked up. When the whitelist just turned them away, what the server's files
/// have by that name is somebody else, so only the door and Xbox count.
pub(super) async fn uuid_of(app: &AppHandle, id: &str, dir: &Path, name: &str) -> Found {
    let known = if at_door(app, id, name) { seen_uuid(app, id, name) } else { known_uuid(app, id, dir, name) };
    match known {
        Some(uuid) => Found::Player(uuid),
        None => gamertags::find(&app.state::<Network>().client, &gamertag_of(name)).await,
    }
}

/// What came of putting a phone player on a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Put {
    /// They're on it (or off it), as the server's own file says.
    Done,
    /// They will be once the server has seen them.
    Waiting,
}

/// Puts a phone player on one of the server's lists or takes them off, and looks that it
/// happened. `name` is theirs on the server or their gamertag, with a dot before it.
pub(super) async fn set_player(app: &AppHandle, id: &str, list: List, name: &str, add: bool) -> Result<Put, String> {
    let tag = gamertags::clean(name).ok_or("Gamertags are letters, numbers and spaces.")?;
    let name = gamertags::player_name(&tag);
    let store = store(&app.state::<Paths>());
    let server = store.get(id).ok_or(GONE)?;
    let dir = store.dir_of(id).ok_or(GONE)?;
    let process = process_of(app, id).filter(|process| !process.state().is_over());
    if !add {
        stop_waiting(app, id, list, &name);
        return take_off(&dir, list, &name, process.as_deref()).await;
    }
    forget_removal(&dir, list, &name);
    let wait = || {
        if server.phones.is_none() {
            return Err(format!("Wisp couldn't look {tag} up. Turn on phones and tablets for this server first, and it lets them in when they join."));
        }
        store
            .update(id, |server| {
                if let Some(phones) = &mut server.phones {
                    phones.waiting.retain(|waiting| waiting.list != list || !waiting.name.eq_ignore_ascii_case(&name));
                    phones.waiting.push(Waiting { list, name: name.clone() });
                }
            })
            .map_err(|error| error.to_string())?;
        netlog(app, Some(id), Level::Info, "phones", &format!("{name} goes on the {} once the server has seen them.", list_name(list)));
        emit(app, id, Change::Changed);
        Ok(Put::Waiting)
    };
    let uuid = match uuid_of(app, id, &dir, &name).await {
        Found::Player(uuid) => uuid,
        Found::NotNow => return wait(),
        // The server cuts long ones short.
        Found::Nobody if at_door(app, id, &name) => return Err(format!("Xbox has no player called {tag}. Type their whole gamertag instead: long ones look cut short here.")),
        Found::Nobody => return Err(format!("Xbox has no player called {tag}. Check the spelling: it's the name Minecraft shows on their phone.")),
    };
    match &process {
        None => players::add(&dir, list, &name, &uuid, now_ms()).map_err(|error| error.to_string())?,
        // The running server reads this list again when it's told to.
        Some(process) if list == List::Whitelist => {
            for _ in 0..3 {
                if !players::has(&dir, list, &uuid) {
                    players::add(&dir, list, &name, &uuid, now_ms()).map_err(|error| error.to_string())?;
                }
                process.send("whitelist reload").await.map_err(|error| error.to_string())?;
                tokio::time::sleep(Duration::from_millis(500)).await;
                if players::has(&dir, list, &uuid) {
                    break;
                }
            }
            if !players::has(&dir, list, &uuid) {
                return Err(format!("The server didn't keep {tag} on its whitelist. Try again."));
            }
        }
        // The others only through the console, which knows whoever has played here.
        Some(process) => {
            process.send(&list.command(true, &name)).await.map_err(|error| error.to_string())?;
            tokio::time::sleep(Duration::from_millis(700)).await;
            if !players::has(&dir, list, &uuid) {
                return wait();
            }
        }
    }
    stop_waiting(app, id, list, &name);
    if list == List::Whitelist {
        if let Some(running) = lock(&app.state::<Hosting>().live).get_mut(id).and_then(|live| live.phones.as_mut()) {
            running.knocks.retain(|knock| !knock.eq_ignore_ascii_case(&name));
        }
        netlog(app, Some(id), Level::Info, "phones", &format!("{name} is on the whitelist ({uuid})."));
    }
    // Who's at the door, or waiting, has changed.
    emit(app, id, Change::Changed);
    Ok(Put::Done)
}

async fn take_off(dir: &Path, list: List, name: &str, process: Option<&ServerProcess>) -> Result<Put, String> {
    let entries = || players::read(dir, list).into_iter().map(|entry| entry.name).filter(|found| found.eq_ignore_ascii_case(name)).collect::<Vec<_>>();
    if let Some(process) = process.filter(|_| list != List::Whitelist) {
        process.send(&list.command(false, name)).await.map_err(|error| error.to_string())?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        if !entries().is_empty() {
            remember_removal(dir, list, name);
        }
        return Ok(Put::Done);
    }
    for entry in entries() {
        players::remove(dir, list, &entry).map_err(|error| error.to_string())?;
    }
    if let Some(process) = process {
        process.send("whitelist reload").await.map_err(|error| error.to_string())?;
    }
    Ok(Put::Done)
}

/// A phone player is in: whatever was waiting for the server to know them.
pub(super) async fn joined(app: &AppHandle, id: &str, name: &str) {
    for waiting in waiting(app, id).into_iter().filter(|waiting| waiting.name.eq_ignore_ascii_case(name)) {
        if let Err(problem) = set_player(app, id, waiting.list, name, true).await {
            netlog(app, Some(id), Level::Warn, "phones", &format!("Couldn't put {name} on the {}: {problem}", list_name(waiting.list)));
        }
    }
}
