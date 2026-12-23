//! A server's playit address when it doesn't come by itself at once: when Wisp asks for it
//! again (said on the server's page, with a countdown), what Wisp does when an address stops
//! answering, and the player's own controls: try now, a new address, make room, start afresh.

use super::*;

/// When Wisp asks playit for a server's address again (nothing while it's asking).
pub(super) fn set_next(app: &AppHandle, id: &str, wait: Option<Duration>) {
    {
        let hosting = app.state::<Hosting>();
        let mut next = lock(&hosting.address_next);
        match wait {
            Some(wait) => next.insert(id.to_string(), now_ms() + wait.as_millis() as i64),
            None => next.remove(id),
        };
    }
    emit(app, id, Change::Changed);
}

/// Something changed that may have fixed it (playit is back, room was made): servers waiting to
/// ask again do it now.
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub fn retry_now(app: &AppHandle) {
    app.state::<Hosting>().address_wake.notify_waiters();
}

/// Stops asking for a server's address, and forgets why it didn't come.
pub(super) fn stop_asking(app: &AppHandle, id: &str) {
    let hosting = app.state::<Hosting>();
    *lock(&hosting.address_tries).entry(id.to_string()).or_default() += 1;
    lock(&hosting.address_problems).remove(id);
    lock(&hosting.address_next).remove(id);
}

/// Waits until a server's address is asked for again.
pub(super) async fn wait_to_retry(app: &AppHandle, id: &str, wait: Duration, says: bool) {
    let hosting = app.state::<Hosting>();
    let woken = hosting.address_wake.notified();
    if says {
        set_next(app, id, Some(wait));
    }
    tokio::select! {
        _ = tokio::time::sleep(wait) => {}
        _ = woken => {}
    }
}

/// The servers here that hold each playit tunnel, by the tunnel's id.
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub fn holders(app: &AppHandle) -> HashMap<String, String> {
    let mut held = HashMap::new();
    for server in store(&app.state::<Paths>()).list() {
        let tunnels = [server.tunnel.clone(), server.voice.as_ref().and_then(|voice| voice.tunnel.clone()), server.phones.as_ref().and_then(|phones| phones.tunnel.clone())];
        held.extend(tunnels.into_iter().flatten().map(|tunnel| (tunnel, server.name.clone())));
    }
    held
}

/// Removes a tunnel from the playit account, to make room for another. A server here that had
/// it goes without an address until it's asked for one again.
#[tauri::command]
pub async fn remove_playit_tunnel(id: String, app: AppHandle) -> Result<(), String> {
    crate::playit::drop_tunnel(&app, &id).await?;
    let store = store(&app.state::<Paths>());
    for server in store.list().into_iter().filter(|server| server.tunnel.as_deref() == Some(&id)) {
        let _ = store.update(&server.id, |server| {
            server.tunnel = None;
            server.address = None;
            server.lost_address = None;
            server.playit_off = true;
        });
        stop_asking(&app, &server.id);
        netlog(&app, Some(&server.id), Level::Info, "playit", "Its playit address was removed, to make room for another server's.");
        emit(&app, &server.id, Change::Changed);
    }
    retry_now(&app);
    Ok(())
}

/// Gives a server a new playit address in place of the one it has (which stops working).
#[tauri::command]
pub async fn renew_server_address(id: String, app: AppHandle) -> Result<HostedView, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    if let Some(tunnel) = &server.tunnel {
        crate::playit::drop_tunnel(&app, tunnel).await?;
    }
    store
        .update(&id, |server| {
            server.lost_address = server.address.take();
            server.tunnel = None;
        })
        .map_err(|error| error.to_string())?;
    set_up_server_address(id, app).await
}

/// Leaves a server without a public address: Wisp stops asking for one, until it's asked to.
#[tauri::command]
pub async fn leave_server_private(id: String, app: AppHandle) -> Result<HostedView, String> {
    let store = store(&app.state::<Paths>());
    let mut dropped = None;
    let server = store
        .update(&id, |server| {
            dropped = server.tunnel.take();
            server.address = None;
            server.lost_address = None;
            server.address_went_to = None;
            server.playit_off = true;
        })
        .map_err(|error| error.to_string())?;
    stop_asking(&app, &id);
    if let Some(tunnel) = dropped {
        let _ = crate::playit::drop_tunnel(&app, &tunnel).await;
    }
    retry_now(&app);
    emit(&app, &id, Change::Changed);
    Ok(view(&app, server))
}

/// How often a running server's tunnel is looked up on its playit account.
const LOOK_EVERY: Duration = Duration::from_secs(if cfg!(debug_assertions) { 10 } else { 120 });

/// While a server runs: a tunnel that was deleted or changed on playit.gg is noticed within two
/// minutes and got again, rather than when somebody can't join.
pub(super) async fn watch(app: AppHandle, id: String) {
    while is_live(&app, &id) {
        tokio::time::sleep(LOOK_EVERY).await;
        let Some(server) = store(&app.state::<Paths>()).get(&id) else { return };
        let (Some(tunnel), Some(address)) = (&server.tunnel, &server.address) else { continue };
        if server.playit_off || lock(&app.state::<Hosting>().address_asks).contains_key(&id) {
            continue;
        }
        if crate::playit::still_there(&app, tunnel, address).await == Some(false) && is_live(&app, &id) {
            netlog(&app, Some(&id), Level::Warn, "playit", &format!("{address} isn't on the playit account any more. Wisp is getting the server an address again."));
            keep_address_while_live(&app, &id).await;
        }
    }
}

/// The address doesn't answer though the server is up: its tunnel is checked with playit.gg,
/// and the connection there made again (unless somebody is playing: they'd be thrown out).
/// Whether the address answers after that.
pub(super) async fn mend(app: &AppHandle, id: &str) -> bool {
    if !crate::playit::keeps_addresses(app) || store(&app.state::<Paths>()).get(id).is_none_or(|server| server.tunnel.is_none()) {
        return false;
    }
    let playing = lock(&app.state::<Hosting>().live).values().any(|live| live.process.as_ref().is_some_and(|process| !process.players().is_empty()));
    netlog(app, Some(id), Level::Info, "check", if playing { "Checking the tunnel with playit.gg." } else { "Checking the tunnel with playit.gg, and connecting there afresh." });
    if !playing {
        let _ = crate::playit::reconnect(app).await;
        for _ in 0..30 {
            if crate::playit::agent_connected(app) {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    let _ = keep_address_from(app, id, Room::Wait).await;
    for wait in [5, 20, 60, 120, 300] {
        tokio::time::sleep(Duration::from_secs(wait)).await;
        let Some(address) = store(&app.state::<Paths>()).get(id).and_then(|server| server.address) else {
            return false;
        };
        if !is_live(app, id) {
            return false;
        }
        if wisp_core::servers::status(&address).await.online {
            netlog(app, Some(id), Level::Info, "check", &format!("{address} answers again: players can join by it."));
            return true;
        }
    }
    false
}
