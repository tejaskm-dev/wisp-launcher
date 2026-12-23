//! A public address for hosted servers through playit.gg.
//!
//! Tester and developer builds made with the "playit" feature run playit's own agent inside Wisp
//! (wisp_core::playit): the player approves this computer once on playit's page, and from then on
//! each server gets its tunnel and address by itself. Public builds carry none of playit's code
//! (playit's terms ask for their written consent first); there the server page walks the player
//! through playit's own app instead, and Wisp checks the address they paste.

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::Paths;

/// Sent while linking: "step" (where linking is), "linked" or "failed".
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub const PLAYIT_EVENT: &str = "playit";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayitView {
    /// This build runs playit's agent itself.
    built_in: bool,
    /// This computer is linked to a playit account.
    linked: bool,
    /// The claim page, while waiting for the player to approve.
    linking: Option<String>,
    /// The agent is carrying players right now.
    running: bool,
    /// The agent is connected to playit.gg right now (it reconnects by itself when it isn't).
    connected: bool,
    /// Something wrong with the link that the player should know (playit.gg forgot this computer).
    problem: Option<String>,
    /// The account is a guest one: playit can end it, and every address with it.
    guest: bool,
    /// The account's email isn't confirmed: playit makes no new addresses until it is.
    unverified: bool,
    /// playit switched this computer off: the account has more computers than its plan allows.
    over_limit: bool,
    /// playit's licence, which builds carrying its agent show (in About).
    notice: Option<&'static str>,
}

#[cfg(feature = "playit")]
const NOTICE: Option<&str> = Some(concat!("Wisp's tester builds include playit.gg's agent, under this licence:\n\n", include_str!("../licenses/playit-agent.txt")));
#[cfg(not(feature = "playit"))]
const NOTICE: Option<&str> = None;

fn secret_path(paths: &Paths) -> std::path::PathBuf {
    paths.data.join("playit").join("agent-secret")
}

/// The link being approved, kept so it isn't lost if Wisp closes meanwhile: playit.gg makes an
/// agent on the account for each one, and an account only has room for so many.
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
fn claim_path(paths: &Paths) -> std::path::PathBuf {
    paths.data.join("playit").join("linking.json")
}

/// What the other servers here hold: their tunnels and ports aren't a server's to take, except
/// `givable` (stopped servers' tunnels, unused longest first) when the account is full.
#[derive(Default)]
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub struct Taken {
    pub tunnels: Vec<String>,
    pub ports: Vec<u16>,
    pub givable: Vec<String>,
    pub waits: bool,
}

/// Why a server's address couldn't be made or checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressProblem {
    pub message: String,
    /// The playit account has no room for another address: the player makes some on playit.gg,
    /// and Wisp gets the address by itself after that.
    pub full: bool,
}

impl From<String> for AddressProblem {
    fn from(message: String) -> Self {
        Self { message, full: false }
    }
}

/// A server's tunnel after Wisp kept it right.
pub struct KeptTunnel {
    pub id: String,
    pub address: String,
    /// It pointed at this other port here, and now points at the server's.
    pub moved_from: Option<u16>,
    /// It's new (the server's old one was gone), so the address is new too.
    pub made: bool,
    /// The account was full, so this tunnel was taken from the stopped server that had it.
    pub taken_from: Option<String>,
}

/// What playit last said about one of this computer's tunnels.
#[derive(Debug, Clone)]
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub struct KnownTunnel {
    pub id: String,
    pub address: String,
    pub local_port: u16,
    /// It sends players to this computer itself (127.0.0.1).
    pub here: bool,
}

/// This computer's playit secret, once linked.
pub fn secret(app: &AppHandle) -> Option<String> {
    let text = std::fs::read_to_string(secret_path(&app.state::<Paths>())).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(feature = "playit")]
mod built_in {
    use std::sync::Mutex as SyncMutex;
    use std::time::{Duration, Instant};

    use tauri::{AppHandle, Emitter, Manager};
    use tauri_plugin_opener::OpenerExt;
    use wisp_core::playit::{self, Agent, ClaimStep, PlayitError};

    use super::{PLAYIT_EVENT, claim_path, secret, secret_path};
    use crate::{Paths, now_ms};

    /// How long a link waits to be approved (playit's codes last about this long).
    const CLAIM_LASTS_MS: i64 = 15 * 60 * 1000;
    /// How often whether playit.gg still knows this computer is asked again.
    const CHECK_EVERY: Duration = Duration::from_secs(60);

    #[derive(Default)]
    pub struct Playit {
        /// The claim code being approved.
        pub linking: SyncMutex<Option<String>>,
        /// A wait for approval is going (one at a time, however often the page is opened).
        waiting: std::sync::atomic::AtomicBool,
        pub agent: tokio::sync::Mutex<Option<Agent>>,
        /// The last check of the link: when, and what was wrong (None when fine).
        checked: SyncMutex<Option<(Instant, Option<String>)>>,
        /// The tunnels playit last said this computer has.
        pub tunnels: SyncMutex<Vec<super::KnownTunnel>>,
        /// What playit last said about the account: a guest one, email not confirmed.
        pub account: SyncMutex<(bool, bool)>,
        /// playit switched this computer off for having too many on the account.
        pub over_limit: std::sync::atomic::AtomicBool,
        /// playit.gg forgot this computer, and the player was told (once per link).
        forgotten: std::sync::atomic::AtomicBool,
    }

    #[derive(Clone, serde::Serialize)]
    #[serde(tag = "kind", rename_all = "kebab-case")]
    enum Event {
        /// "visit" (the page isn't open yet), "approve" (open, waiting), "approved" (finishing).
        Step { step: &'static str },
        Linked,
        Failed { message: String },
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Pending {
        code: String,
        at: i64,
    }

    /// The link being approved, from before Wisp last closed, if it's still young enough.
    fn pending(app: &AppHandle) -> Option<String> {
        let text = std::fs::read_to_string(claim_path(&app.state::<Paths>())).ok()?;
        let pending: Pending = serde_json::from_str(&text).ok()?;
        (now_ms() - pending.at < CLAIM_LASTS_MS).then_some(pending.code)
    }

    fn keep_pending(app: &AppHandle, code: &str) {
        let path = claim_path(&app.state::<Paths>());
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if let Ok(text) = serde_json::to_string(&Pending { code: code.to_string(), at: now_ms() }) {
            let _ = std::fs::write(path, text);
        }
    }

    fn forget_pending(app: &AppHandle) {
        let _ = std::fs::remove_file(claim_path(&app.state::<Paths>()));
    }

    /// Carries on with a link from before Wisp closed, if one was waiting to be approved.
    pub fn resume(app: &AppHandle) {
        if secret(app).is_some() {
            forget_pending(app);
            return;
        }
        if let Some(code) = pending(app) {
            *lock(&app.state::<Playit>().linking) = Some(code.clone());
            wait_for_approval(app, code);
        }
    }

    /// Whether playit.gg still knows this computer (asked at most once a minute). A problem to
    /// show the player, or None when it's fine or can't be asked right now.
    pub async fn problem(app: &AppHandle) -> Option<String> {
        let secret = secret(app)?;
        {
            let state = app.state::<Playit>();
            let checked = lock(&state.checked);
            if let Some((at, problem)) = checked.as_ref()
                && at.elapsed() < CHECK_EVERY
            {
                return problem.clone();
            }
        }
        let problem = match playit::check(&secret).await {
            Err(PlayitError::NotLinked) => Some("playit.gg doesn't know this computer any more: it was removed there, or the guest account it was linked with ended. Link it again (signing in to playit keeps it).".to_string()),
            _ => None,
        };
        *lock(&app.state::<Playit>().checked) = Some((Instant::now(), problem.clone()));
        problem
    }

    fn lock<T>(mutex: &SyncMutex<T>) -> std::sync::MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn linking_url(app: &AppHandle) -> Option<String> {
        lock(&app.state::<Playit>().linking).as_deref().map(playit::claim_url)
    }

    pub fn running(app: &AppHandle) -> bool {
        app.state::<Playit>().agent.try_lock().ok().is_some_and(|agent| agent.as_ref().is_some_and(Agent::running))
    }

    pub fn connected(app: &AppHandle) -> bool {
        app.state::<Playit>().agent.try_lock().ok().is_some_and(|agent| agent.as_ref().is_some_and(Agent::connected))
    }

    /// Writes the agent's notes in the connection log, and tells the player what needs them.
    fn notes(app: &AppHandle) -> playit::Notes {
        use wisp_core::netlog::Level;
        use wisp_core::notifications::{Category, Notification};
        use wisp_core::playit::AgentNote;
        let app = app.clone();
        // The last time a dropped connection was written down (a flapping network would fill the
        // log otherwise: every drop is noted, but only one "trying again" a minute).
        let last_lost = std::sync::Arc::new(SyncMutex::new(None::<Instant>));
        std::sync::Arc::new(move |note: AgentNote| {
            let log = |level, text: &str| crate::connections::note(&app, None, level, "playit", text);
            match note {
                AgentNote::Connected => {
                    app.state::<Playit>().over_limit.store(false, std::sync::atomic::Ordering::SeqCst);
                    app.state::<Playit>().forgotten.store(false, std::sync::atomic::Ordering::SeqCst);
                    log(Level::Info, "Connected to playit.gg: players can come in through the server's playit address.");
                }
                AgentNote::OverLimit => {
                    let was = app.state::<Playit>().over_limit.swap(true, std::sync::atomic::Ordering::SeqCst);
                    if !was {
                        log(Level::Problem, &format!("playit switched this computer off: {}.", playit::why_off("AgentOverLimit")));
                        let notification = Notification::new(format!("playit-over-limit:{}", now_ms()), Category::Servers, "playit switched this computer off", now_ms())
                            .body("Your playit account has more computers linked than its plan allows. Remove one you don't use any more on playit.gg (Agents); your servers' addresses work again by themselves.");
                        crate::notifications::push(&app, notification, false);
                    }
                }
                AgentNote::Account { guest, unverified } => {
                    let before = std::mem::replace(&mut *lock(&app.state::<Playit>().account), (guest, unverified));
                    if guest && !before.0 {
                        log(Level::Warn, "This computer is linked to a playit guest account. playit can end guest accounts, and every address with them: link again signed in to keep your addresses.");
                    }
                    if unverified && !before.1 {
                        log(Level::Warn, "The playit account's email isn't confirmed: playit makes no new addresses until it is (the link is in playit's email).");
                    }
                }
                AgentNote::Lost { why, retry_in } => {
                    let mut last = lock(&last_lost);
                    if last.is_none_or(|at| at.elapsed() > Duration::from_secs(60)) {
                        *last = Some(Instant::now());
                        log(Level::Problem, &format!("Lost playit.gg: {why}. Players can't come in through the playit address until it's back; trying again in {} s (and on its own after that).", retry_in.as_secs()));
                    }
                }
                // Told once: each start of a server tries the same key again.
                AgentNote::NotLinked if app.state::<Playit>().forgotten.swap(true, std::sync::atomic::Ordering::SeqCst) => return,
                AgentNote::NotLinked => {
                    log(Level::Problem, "playit.gg no longer takes this computer's key (it was removed there, or the guest account it was linked with ended). Link it again on a server's page.");
                    lock(&app.state::<Playit>().checked).take();
                    let notification = Notification::new(format!("playit-unlinked:{}", now_ms()), Category::Servers, "playit.gg forgot this computer", now_ms())
                        .body("Your servers' playit addresses stopped working. Link playit again on a server's page (signing in to playit, not a guest account, keeps it).");
                    crate::notifications::push(&app, notification, false);
                }
                AgentNote::TunnelOff { address, reason } => log(Level::Problem, &format!("playit turned the tunnel for {address} off: {}. Players can't join by that address until then.", playit::why_off(&reason))),
                AgentNote::TunnelOn { address } => log(Level::Info, &format!("The tunnel for {address} is on again.")),
                AgentNote::Trouble { what, count, here } => log(if here { Level::Problem } else { Level::Warn }, &format!("{count}× {what}.")),
                AgentNote::Tunnels(tunnels) => {
                    let known: Vec<super::KnownTunnel> = tunnels.into_iter().map(|tunnel| super::KnownTunnel { id: tunnel.id, address: tunnel.address, local_port: tunnel.local_port, here: tunnel.here }).collect();
                    *lock(&app.state::<Playit>().tunnels) = known.clone();
                    // Every server's address and port checked against what playit says.
                    crate::hosting::playit_tunnels(&app, &known);
                }
            }
            crate::hosting::playit_changed(&app);
        })
    }

    /// Opens playit's claim page and waits (in the background) for the player to approve. The
    /// same link carries on however often the page is opened again, and after Wisp restarts, so
    /// playit.gg doesn't make a second agent for one computer.
    pub fn link(app: &AppHandle) -> Result<String, String> {
        let code = {
            let state = app.state::<Playit>();
            let mut linking = lock(&state.linking);
            if linking.is_none() {
                *linking = Some(pending(app).unwrap_or_else(playit::claim_code));
            }
            linking.clone().unwrap_or_default()
        };
        keep_pending(app, &code);
        let url = playit::claim_url(&code);
        let _ = app.opener().open_url(&url, None::<&str>);
        wait_for_approval(app, code);
        Ok(url)
    }

    /// Waits for the player to approve `code` on playit's page (unless that's being waited for
    /// already), then keeps the agent's key.
    fn wait_for_approval(app: &AppHandle, code: String) {
        use std::sync::atomic::Ordering;
        if app.state::<Playit>().waiting.swap(true, Ordering::SeqCst) {
            return;
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let version = format!("Wisp {}", env!("CARGO_PKG_VERSION"));
            let step = {
                let app = app.clone();
                move |step: ClaimStep| {
                    let step = match step {
                        ClaimStep::Visit => "visit",
                        ClaimStep::Approve => "approve",
                        ClaimStep::Approved => "approved",
                    };
                    let _ = app.emit(PLAYIT_EVENT, Event::Step { step });
                }
            };
            let result = playit::claim(&code, &version, &step).await;
            app.state::<Playit>().waiting.store(false, Ordering::SeqCst);
            let still_ours = lock(&app.state::<Playit>().linking).as_deref() == Some(code.as_str());
            if !still_ours {
                return;
            }
            lock(&app.state::<Playit>().linking).take();
            forget_pending(&app);
            let event = match result {
                Ok(secret) => match save(&app, &secret) {
                    Ok(()) => {
                        lock(&app.state::<Playit>().checked).take();
                        // An agent still going with the key before this one makes way for it.
                        if let Some(agent) = app.state::<Playit>().agent.lock().await.take() {
                            agent.stop();
                        }
                        // Every server gets its address now, by itself.
                        crate::hosting::playit_linked(&app);
                        Event::Linked
                    }
                    Err(error) => Event::Failed { message: format!("Couldn't keep playit's key: {error}") },
                },
                Err(error) => Event::Failed { message: error.to_string() },
            };
            let _ = app.emit(PLAYIT_EVENT, event);
        });
    }

    fn save(app: &AppHandle, secret: &str) -> std::io::Result<()> {
        let path = secret_path(&app.state::<Paths>());
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(&path, secret)?;
        // Only this user reads it.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }

    pub async fn unlink(app: &AppHandle) {
        lock(&app.state::<Playit>().linking).take();
        lock(&app.state::<Playit>().checked).take();
        lock(&app.state::<Playit>().tunnels).clear();
        forget_pending(app);
        if let Some(agent) = app.state::<Playit>().agent.lock().await.take() {
            agent.stop();
        }
        let _ = std::fs::remove_file(secret_path(&app.state::<Paths>()));
    }

    /// Connects the agent once, so playit.gg knows its version: until a new link's agent has, it
    /// counts as too old to have tunnels made for it. Whether it connected.
    async fn introduced(app: &AppHandle) -> bool {
        if ensure_running(app).await.is_err() {
            return false;
        }
        for _ in 0..40 {
            if connected(app) {
                // playit.gg takes a moment to note it.
                tokio::time::sleep(Duration::from_secs(1)).await;
                if !crate::hosting::any_live(app) {
                    stop(app).await;
                }
                return true;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        false
    }

    /// A server's tunnel, kept pointed at its port (made if it has none), and its address.
    pub async fn keep_tunnel(app: &AppHandle, tunnel_id: Option<&str>, address: Option<&str>, name: &str, port: u16, taken: &playit::Taken) -> Result<super::KeptTunnel, super::AddressProblem> {
        let secret = secret(app).ok_or_else(|| "Link Wisp to playit.gg first.".to_string())?;
        let mut kept = playit::keep_tunnel(&secret, tunnel_id, address, name, port, taken).await;
        if matches!(kept, Err(PlayitError::TooOld)) && introduced(app).await {
            kept = playit::keep_tunnel(&secret, tunnel_id, address, name, port, taken).await;
        }
        let kept = kept.map_err(|error| super::AddressProblem { message: error.to_string(), full: matches!(error, PlayitError::Full { .. }) })?;
        // The agent carries it at once, rather than within half a minute.
        if let Some(agent) = app.state::<Playit>().agent.lock().await.as_ref() {
            agent.refresh();
        }
        Ok(super::KeptTunnel { id: kept.tunnel.id, address: kept.tunnel.address, moved_from: kept.moved_from, made: kept.made, taken_from: kept.taken_from })
    }

    /// Keeps a UDP tunnel to a port here (voice chat), and says its id and address.
    pub async fn keep_udp_tunnel(app: &AppHandle, tunnel_id: Option<&str>, name: &str, port: u16) -> Result<(String, String), String> {
        let secret = secret(app).ok_or("Link Wisp to playit.gg first.")?;
        let mut kept = playit::keep_udp_tunnel(&secret, tunnel_id, name, port).await;
        if matches!(kept, Err(PlayitError::TooOld)) && introduced(app).await {
            kept = playit::keep_udp_tunnel(&secret, tunnel_id, name, port).await;
        }
        let tunnel = kept.map_err(|error| error.to_string())?;
        if let Some(agent) = app.state::<Playit>().agent.lock().await.as_ref() {
            agent.refresh();
        }
        Ok((tunnel.id, tunnel.address))
    }

    /// Keeps the tunnel phones come in through, to a port here.
    pub async fn keep_phone_tunnel(app: &AppHandle, tunnel_id: Option<&str>, name: &str, port: u16) -> Result<super::PhoneTunnel, String> {
        let secret = secret(app).ok_or("Link Wisp to playit.gg first.")?;
        let mut kept = playit::keep_phone_tunnel(&secret, tunnel_id, name, port).await;
        if matches!(kept, Err(PlayitError::TooOld)) && introduced(app).await {
            kept = playit::keep_phone_tunnel(&secret, tunnel_id, name, port).await;
        }
        let tunnel = kept.map_err(|error| error.to_string())?;
        if let Some(agent) = app.state::<Playit>().agent.lock().await.as_ref() {
            agent.refresh();
        }
        Ok(super::PhoneTunnel { id: tunnel.id, host: tunnel.host, token: tunnel.token })
    }

    /// Deletes a tunnel this computer no longer needs on playit.gg, so the account has room.
    pub async fn drop_tunnel(app: &AppHandle, id: &str) -> Result<(), String> {
        let secret = secret(app).ok_or("Link Wisp to playit.gg first.")?;
        playit::drop_tunnel(&secret, id).await.map_err(|error| error.to_string())?;
        lock(&app.state::<Playit>().tunnels).retain(|tunnel| tunnel.id != id);
        if let Some(agent) = app.state::<Playit>().agent.lock().await.as_ref() {
            agent.refresh();
        }
        Ok(())
    }

    /// Starts the agent, if this computer is linked and it isn't going already.
    pub async fn ensure_running(app: &AppHandle) -> Result<(), String> {
        let Some(secret) = secret(app) else {
            return Ok(());
        };
        let state = app.state::<Playit>();
        let mut agent = state.agent.lock().await;
        if agent.as_ref().is_some_and(Agent::running) {
            return Ok(());
        }
        match Agent::start(&secret, notes(app)).await {
            Ok(started) => {
                *agent = Some(started);
                Ok(())
            }
            Err(error) => {
                // Forgotten while Wisp was closed: said as plainly as when it happens while it's open.
                if matches!(error, PlayitError::NotLinked) {
                    notes(app)(playit::AgentNote::NotLinked);
                }
                Err(error.to_string())
            }
        }
    }

    pub async fn stop(app: &AppHandle) {
        if let Some(agent) = app.state::<Playit>().agent.lock().await.take() {
            agent.stop();
        }
    }
}

#[cfg(feature = "playit")]
pub use built_in::Playit;

/// Registers what the built-in agent needs (nothing in builds without it).
pub fn manage(app: &tauri::App) {
    #[cfg(feature = "playit")]
    {
        app.manage(Playit::default());
        // A link that was waiting to be approved when Wisp last closed carries on.
        built_in::resume(app.handle());
    }
    #[cfg(not(feature = "playit"))]
    let _ = app;
}

#[tauri::command]
pub async fn get_playit(app: AppHandle) -> Result<PlayitView, String> {
    #[cfg(feature = "playit")]
    {
        let state = app.state::<Playit>();
        let (guest, unverified) = state.account.lock().map(|account| *account).unwrap_or_default();
        return Ok(PlayitView {
            built_in: true,
            linked: secret(&app).is_some(),
            linking: built_in::linking_url(&app),
            running: built_in::running(&app),
            connected: built_in::connected(&app),
            problem: built_in::problem(&app).await,
            guest,
            unverified,
            over_limit: state.over_limit.load(std::sync::atomic::Ordering::SeqCst),
            notice: NOTICE,
        });
    }
    #[cfg(not(feature = "playit"))]
    Ok(PlayitView { built_in: false, linked: secret(&app).is_some(), linking: None, running: false, connected: false, problem: None, guest: false, unverified: false, over_limit: false, notice: NOTICE })
}

/// Opens playit's page to link this computer, and returns its address (for showing too).
#[tauri::command]
pub async fn link_playit(app: AppHandle) -> Result<String, String> {
    #[cfg(feature = "playit")]
    return built_in::link(&app);
    #[cfg(not(feature = "playit"))]
    {
        let _ = app;
        Err(NOT_BUILT_IN.into())
    }
}

#[tauri::command]
pub async fn unlink_playit(app: AppHandle) -> Result<(), String> {
    #[cfg(feature = "playit")]
    built_in::unlink(&app).await;
    #[cfg(not(feature = "playit"))]
    let _ = app;
    Ok(())
}

#[cfg(not(feature = "playit"))]
const NOT_BUILT_IN: &str = "This copy of Wisp doesn't run playit itself. Use playit's own app: the server's page shows how.";

/// A server's tunnel, kept pointed at its port, made if it has none (built-in agent only).
/// `taken` is the other servers' tunnels and ports here, which aren't this one's to take unless
/// the account is full: then the first of its `givable` (stopped servers' tunnels) is.
pub async fn keep_tunnel(app: &AppHandle, tunnel_id: Option<&str>, address: Option<&str>, name: &str, port: u16, taken: Taken) -> Result<KeptTunnel, AddressProblem> {
    #[cfg(feature = "playit")]
    return built_in::keep_tunnel(app, tunnel_id, address, name, port, &wisp_core::playit::Taken { tunnels: taken.tunnels, ports: taken.ports, givable: taken.givable, waits: taken.waits }).await;
    #[cfg(not(feature = "playit"))]
    {
        let _ = (app, tunnel_id, address, name, port, taken);
        Err(NOT_BUILT_IN.to_string().into())
    }
}

/// Keeps a UDP tunnel to a port here (a server's voice chat): its id and address. Not in builds
/// without the agent.
pub async fn keep_udp_tunnel(app: &AppHandle, tunnel_id: Option<&str>, name: &str, port: u16) -> Result<(String, String), String> {
    #[cfg(feature = "playit")]
    return built_in::keep_udp_tunnel(app, tunnel_id, name, port).await;
    #[cfg(not(feature = "playit"))]
    {
        let _ = (app, tunnel_id, name, port);
        Err(NOT_BUILT_IN.into())
    }
}

/// The tunnel phones come in through: what players type, and the token Geyser answers with (never
/// logged or shown).
pub struct PhoneTunnel {
    pub id: String,
    pub host: String,
    pub token: String,
}

/// Keeps a tunnel for phones to a port here. Not in builds without the agent.
pub async fn keep_phone_tunnel(app: &AppHandle, tunnel_id: Option<&str>, name: &str, port: u16) -> Result<PhoneTunnel, String> {
    #[cfg(feature = "playit")]
    return built_in::keep_phone_tunnel(app, tunnel_id, name, port).await;
    #[cfg(not(feature = "playit"))]
    {
        let _ = (app, tunnel_id, name, port);
        Err(NOT_BUILT_IN.into())
    }
}

/// Deletes a tunnel this computer no longer needs (its server was deleted or uses another
/// address), so the playit account has room for another. Nothing in builds without the agent.
pub async fn drop_tunnel(app: &AppHandle, id: &str) -> Result<(), String> {
    #[cfg(feature = "playit")]
    return built_in::drop_tunnel(app, id).await;
    #[cfg(not(feature = "playit"))]
    {
        let _ = (app, id);
        Ok(())
    }
}

/// Why playit's addresses here can't work at all, when playit.gg no longer knows this computer.
pub async fn problem(app: &AppHandle) -> Option<String> {
    #[cfg(feature = "playit")]
    return built_in::problem(app).await;
    #[cfg(not(feature = "playit"))]
    {
        let _ = app;
        None
    }
}

/// Whether Wisp makes and keeps playit addresses itself here: a build carrying the agent, linked.
pub fn keeps_addresses(app: &AppHandle) -> bool {
    cfg!(feature = "playit") && secret(app).is_some()
}

/// The tunnels playit last said this computer has (none in builds without the agent).
pub fn known_tunnels(app: &AppHandle) -> Vec<KnownTunnel> {
    #[cfg(feature = "playit")]
    return app.state::<Playit>().tunnels.lock().map(|tunnels| tunnels.clone()).unwrap_or_default();
    #[cfg(not(feature = "playit"))]
    {
        let _ = app;
        Vec::new()
    }
}

/// Whether the built-in agent is going (it carries players to the door from this computer).
pub fn agent_running(app: &AppHandle) -> bool {
    #[cfg(feature = "playit")]
    return built_in::running(app);
    #[cfg(not(feature = "playit"))]
    {
        let _ = app;
        false
    }
}

/// Whether the built-in agent is connected to playit.gg right now.
pub fn agent_connected(app: &AppHandle) -> bool {
    #[cfg(feature = "playit")]
    return built_in::connected(app);
    #[cfg(not(feature = "playit"))]
    {
        let _ = app;
        false
    }
}

/// Starts the agent for a server that's starting (when this computer is linked).
pub async fn server_starting(app: &AppHandle) -> Result<(), String> {
    #[cfg(feature = "playit")]
    return built_in::ensure_running(app).await;
    #[cfg(not(feature = "playit"))]
    {
        let _ = app;
        Ok(())
    }
}

/// Stops the agent once no server here needs it.
pub async fn servers_stopped(app: &AppHandle) {
    #[cfg(feature = "playit")]
    built_in::stop(app).await;
    #[cfg(not(feature = "playit"))]
    let _ = app;
}
