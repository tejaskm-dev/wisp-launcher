//! Phones, tablets and Windows' own Minecraft on a hosted server, as one switch (see
//! `wisp_core::hosting::phones`): what they come in through goes in the server, playit gives them
//! an address, and both are put right again each time the server starts.

use std::net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use wisp_core::hosting::HostedServer;
use wisp_core::hosting::phones::{self, Phones, Said, Way};
use wisp_core::hosting::process::ConsoleLine;
use wisp_core::launch::LaunchUpdate;
use wisp_core::netlog::Level;
use wisp_core::tunnel;

use super::{Change, GONE, HostedView, Hosting, STOP_FIRST, emit, is_live, lock, netlog, now_ms, store, view};
use crate::{Network, Paths};

/// How a server's phones are doing while it runs.
#[derive(Default)]
pub(super) struct Running {
    /// Geyser said it takes them.
    ready: bool,
    /// The router's openings (TCP and UDP), when they come in that way.
    openings: Vec<Arc<tunnel::upnp::Mapping>>,
}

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
    /// "stopped", "restart" (it runs from before phones were turned on), "starting" or "ready".
    state: &'static str,
    /// Why they can't come in from anywhere.
    problem: Option<String>,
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
            Some(Some(_)) => "starting",
        },
        problem,
    })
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

/// The code to scan with a phone, for where it can join from now.
#[tauri::command]
pub async fn get_phone_code(id: String, app: AppHandle) -> Result<Option<phones::Code>, String> {
    let view = view(&app, store(&app.state::<Paths>()).get(&id).ok_or(GONE)?);
    let Some(seen) = &view.phone_play else {
        return Ok(None);
    };
    let at = seen.host.as_deref().map(|host| (host, seen.port)).or(seen.lan_host.as_deref().map(|host| (host, seen.lan_port)));
    Ok(at.and_then(|(host, port)| phones::code(&phones::join_link(&view.server.name, host, port))))
}

/// Before the server starts: newer builds every few days (phones update themselves and leave an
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

/// The server stopped: the router's openings go.
pub(super) async fn ended(running: Option<Running>) {
    for opening in running.map(|running| running.openings).unwrap_or_default() {
        opening.remove().await;
    }
}

/// What Geyser says in the console: whether phones can join yet, and from where.
pub(super) fn console(app: &AppHandle, id: &str, lines: &[ConsoleLine]) {
    let said: Vec<Said> = lines.iter().filter_map(|line| phones::read_line(&line.text)).collect();
    if said.is_empty() {
        return;
    }
    for said in said {
        match said {
            Said::Ready => {
                let hosting = app.state::<Hosting>();
                if let Some(phones) = lock(&hosting.live).get_mut(id).and_then(|live| live.phones.as_mut()) {
                    phones.ready = true;
                }
                netlog(app, Some(id), Level::Info, "phones", "Geyser is up: phones can join.");
            }
            Said::Registered => {
                netlog(app, Some(id), Level::Info, "phones", "playit answers for this server: phones can join from anywhere.");
                set_problem(app, id, None);
            }
            Said::NotRegistered => {
                netlog(app, Some(id), Level::Problem, "phones", "playit didn't take this server's phone address, so phones can join on this network only.");
                set_problem(app, id, Some("playit isn't answering for phones right now, so they can join on this network only.".into()));
            }
        }
    }
    emit(app, id, Change::Changed);
}
