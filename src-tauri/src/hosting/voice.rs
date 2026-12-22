//! Simple Voice Chat on a hosted server, set up in one click (see `wisp_core::hosting::voice`):
//! a port of its own, a playit UDP tunnel to it, and the mod's config telling players' games
//! where to send their voice. Kept right every time the server starts.

use tauri::{AppHandle, Manager};
use wisp_core::hosting::voice::{self, Voice};
use wisp_core::netlog::Level;

use super::{Change, GONE, HostedView, STOP_FIRST, emit, is_live, netlog, store, view};
use crate::Paths;

/// Ports other servers use (their game's and their voice chat's), so this one's voice gets its own.
fn taken_ports(app: &AppHandle, id: &str) -> Vec<u16> {
    let store = store(&app.state::<Paths>());
    store
        .list()
        .into_iter()
        .filter(|other| other.id != id)
        .flat_map(|other| [other.voice.as_ref().map(|voice| voice.port), store.port_of(&other.id)])
        .flatten()
        .collect()
}

/// Makes or keeps the voice tunnel, and writes the config to match. A problem is logged, and
/// players still talk on the same network.
async fn keep(app: &AppHandle, id: &str, voice: Voice) -> Result<Voice, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(id).ok_or(GONE)?;
    let dir = store.dir_of(id).ok_or(GONE)?;
    let mut voice = voice;
    if crate::playit::keeps_addresses(app) {
        match crate::playit::keep_udp_tunnel(app, voice.tunnel.as_deref(), &server.name, voice.port).await {
            Ok((tunnel, address)) => {
                if voice.address.as_deref() != Some(address.as_str()) {
                    netlog(app, Some(id), Level::Info, "voice", &format!("Voice chat comes in at {address} (playit, UDP), to port {} here.", voice.port));
                }
                voice.tunnel = Some(tunnel);
                voice.address = Some(address);
            }
            Err(problem) => netlog(app, Some(id), Level::Problem, "voice", &format!("Couldn't get voice chat its playit address: {problem}")),
        }
    }
    if voice::write_config(&voice::config_path(&server, &dir), voice.port, voice.address.as_deref()).map_err(|error| format!("Couldn't write voice chat's settings: {error}"))? {
        netlog(app, Some(id), Level::Info, "voice", "Set voice chat's port and address in its settings.");
    }
    let kept = voice.clone();
    store.update(id, |server| server.voice = Some(kept)).map_err(|error| error.to_string())?;
    Ok(voice)
}

/// Sets voice chat up: its port, its playit address, its settings.
#[tauri::command]
pub async fn set_up_voice_chat(id: String, app: AppHandle) -> Result<HostedView, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    if !voice::has_voice_chat(&server, &dir) {
        return Err("This server doesn't have Simple Voice Chat. Add it on its Mods tab first.".into());
    }
    let voice = server.voice.clone().unwrap_or_else(|| Voice { port: voice::pick_port(&taken_ports(&app, &id)), tunnel: None, address: None });
    let voice = keep(&app, &id, voice).await?;
    if voice.address.is_none() && crate::playit::keeps_addresses(&app) {
        return Err("playit.gg didn't give voice chat an address. Try again in a moment.".into());
    }
    let _ = store.update(&id, |server| server.voice_asked = true);
    if is_live(&app, &id) {
        netlog(&app, Some(&id), Level::Info, "voice", "Voice chat works for everyone once the server restarts.");
    }
    emit(&app, &id, Change::Changed);
    Ok(view(&app, store.get(&id).ok_or(GONE)?))
}

/// "Not now": Wisp doesn't ask about voice chat on this server again.
#[tauri::command]
pub async fn dismiss_voice_chat(id: String, app: AppHandle) -> Result<HostedView, String> {
    let store = store(&app.state::<Paths>());
    let server = store.update(&id, |server| server.voice_asked = true).map_err(|error| error.to_string())?;
    emit(&app, &id, Change::Changed);
    Ok(view(&app, server))
}

/// Turns Wisp's voice chat set-up off: the tunnel goes, the settings stay as they are.
#[tauri::command]
pub async fn remove_voice_chat(id: String, app: AppHandle) -> Result<HostedView, String> {
    if is_live(&app, &id) {
        return Err(STOP_FIRST.into());
    }
    let store = store(&app.state::<Paths>());
    let tunnel = store.get(&id).ok_or(GONE)?.voice.and_then(|voice| voice.tunnel);
    let server = store.update(&id, |server| server.voice = None).map_err(|error| error.to_string())?;
    if let Some(tunnel) = tunnel {
        let _ = crate::playit::drop_tunnel(&app, &tunnel).await;
    }
    emit(&app, &id, Change::Changed);
    Ok(view(&app, server))
}

/// Before the server starts: voice chat's settings and tunnel as they should be (the host may
/// have changed the port, or playit the address).
/// The settings are written before the server reads them; the tunnel is checked meanwhile (an
/// address playit changed reaches the settings, and players, at the next start).
pub(super) fn before_start(app: &AppHandle, id: &str) {
    let store = store(&app.state::<Paths>());
    let (Some(server), Some(dir)) = (store.get(id), store.dir_of(id)) else {
        return;
    };
    let Some(voice) = server.voice.clone() else {
        return;
    };
    let _ = voice::write_config(&voice::config_path(&server, &dir), voice.port, voice.address.as_deref());
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        if let Err(problem) = keep(&app, &id, voice).await {
            netlog(&app, Some(&id), Level::Warn, "voice", &problem);
        }
    });
}
