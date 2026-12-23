//! playit.gg's agent on this phone: linking it once, and keeping servers' addresses right.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use wisp_core::hosting as core;
use wisp_core::netlog::Level;
use wisp_core::playit::{self, Agent, AgentNote, Kind, PlayitError, Taken};

use super::address::Problem;
use super::{Host, PHONE, lock, now_ms};
use crate::value;

/// How long a link waits to be approved.
const CLAIM_LASTS_MS: i64 = 15 * 60 * 1000;
/// How often a running server's address is held against what playit says.
const LOOK_EVERY: Duration = Duration::from_secs(120);

/// playit's licence, which apps that carry its agent show.
const NOTICE: &str = concat!("Wisp includes playit.gg's agent, under this licence:\n\n", include_str!("../../../../src-tauri/licenses/playit-agent.txt"));

#[derive(Default)]
pub struct Playit {
    agent: tokio::sync::Mutex<Option<Agent>>,
    /// The code being approved on playit.gg.
    linking: Mutex<Option<String>>,
    /// Why the last try at linking didn't work.
    failed: Mutex<Option<String>>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// playit.gg forgot this phone: only linking again helps.
    forgotten: bool,
    over_limit: bool,
    guest: bool,
    unverified: bool,
    retry_at: Option<i64>,
}

fn problem_of(error: &PlayitError) -> Problem {
    Problem { message: error.to_string(), full: matches!(error, PlayitError::Full(_)), unlinked: matches!(error, PlayitError::NotLinked) }
}

/// How long to wait before asking again, after so many tries that didn't work (as on a computer).
fn retry_in(tries: usize, problem: &Problem) -> Duration {
    Duration::from_secs(match tries {
        _ if problem.unlinked => 300,
        0..90 if problem.full => 10,
        0..=1 => 5,
        2 => 15,
        3 => 30,
        4..20 => 60,
        _ => 300,
    })
}

fn is_playit(address: &str) -> bool {
    let host = address.rsplit_once(':').map_or(address, |(host, _)| host).trim_end_matches('.').to_ascii_lowercase();
    [".joinmc.link", ".ply.gg", ".playit.gg", ".playit.plus"].iter().any(|end| host.ends_with(end))
}

impl Host {
    fn playit_file(&self, name: &str) -> PathBuf {
        self.0.root.join("playit").join(name)
    }

    fn secret(&self) -> Option<String> {
        std::fs::read_to_string(self.playit_file("agent-secret")).ok().map(|text| text.trim().to_string()).filter(|text| !text.is_empty())
    }

    pub(super) async fn address_call(&self, method: &str, params: &Value) -> Result<Value, String> {
        let id = || value::<String>(params, "id");
        match method {
            "get_playit" => {
                let connected = self.0.playit.agent.lock().await.as_ref().is_some_and(Agent::connected);
                let linked = self.secret().is_some();
                let state = lock(&self.0.playit.state);
                Ok(json!({
                    "builtIn": true, "linked": linked, "running": connected, "connected": connected,
                    "linking": lock(&self.0.playit.linking).as_deref().map(playit::claim_url),
                    "linkFailed": lock(&self.0.playit.failed).clone(),
                    "problem": (linked && state.forgotten).then_some("playit.gg doesn't know this phone any more: it was removed there, or the guest account it was linked with ended. Link it again."),
                    "guest": state.guest, "unverified": state.unverified, "overLimit": state.over_limit, "retryAt": state.retry_at,
                    "name": std::fs::read_to_string(self.playit_file("name")).ok(),
                    "notice": NOTICE,
                }))
            }
            "link_playit" => Ok(json!(playit::claim_url(&self.link()))),
            "unlink_playit" => {
                self.stop_agent().await;
                for name in ["agent-secret", "linking", "name"] {
                    let _ = std::fs::remove_file(self.playit_file(name));
                }
                lock(&self.0.playit.linking).take();
                *lock(&self.0.playit.state) = State::default();
                Ok(Value::Null)
            }
            "get_playit_account" => {
                let secret = self.secret().ok_or("Link Wisp to playit.gg first.")?;
                let (agent, account) = tokio::join!(playit::agent_id(&secret), playit::account(&secret));
                let (agent, account) = (agent.map_err(|error| error.to_string())?, account.map_err(|error| error.to_string())?);
                let servers = self.store().list();
                Ok(json!({
                    "name": std::fs::read_to_string(self.playit_file("name")).ok(),
                    "allowed": account.allowed, "used": account.used,
                    "tunnels": account.tunnels.iter().map(|tunnel| json!({
                        "id": tunnel.id, "name": tunnel.name, "address": tunnel.address,
                        "kind": match tunnel.kind { Kind::Minecraft => "minecraft", Kind::Phones => "phones", Kind::Voice => "voice", Kind::Other => "other" },
                        "here": tunnel.agent.as_deref() == Some(agent.as_str()), "computer": tunnel.agent_name,
                        "server": servers.iter().find(|server| server.tunnel.as_deref() == Some(tunnel.id.as_str())).map(|server| &server.name),
                    })).collect::<Vec<_>>(),
                }))
            }
            "reconnect_playit" => {
                self.stop_agent().await;
                self.note(None, Level::Info, "playit", "Connecting to playit.gg afresh.");
                self.0.wake.notify_waiters();
                Ok(Value::Null)
            }
            "remove_playit_tunnel" => {
                let id = id()?;
                playit::drop_tunnel(&self.secret().ok_or("Link Wisp to playit.gg first.")?, &id).await.map_err(|error| error.to_string())?;
                for server in self.store().list().into_iter().filter(|server| server.tunnel.as_deref() == Some(id.as_str())) {
                    let _ = self.store().update(&server.id, |server| {
                        server.lost_address = server.address.take();
                        server.tunnel = None;
                        server.playit_off = true;
                    });
                    self.changed(&server.id);
                }
                self.0.wake.notify_waiters();
                Ok(Value::Null)
            }
            "set_up_server_address" => {
                let id = id()?;
                self.store().update(&id, |server| server.playit_off = false).map_err(|error| error.to_string())?;
                if self.secret().is_none() {
                    return Err("Link Wisp to playit.gg first.".into());
                }
                self.settle(&id).await.map_err(|problem| problem.message)?;
                // The run of tries for it hears it's done (or that it's wanted again).
                self.0.wake.notify_waiters();
                self.view_of(&id)
            }
            "renew_server_address" => {
                let id = id()?;
                let server = self.record(&id)?.0;
                let secret = self.secret().ok_or("Link Wisp to playit.gg first.")?;
                if let Some(tunnel) = &server.tunnel {
                    playit::drop_tunnel(&secret, tunnel).await.map_err(|error| error.to_string())?;
                }
                self.store()
                    .update(&id, |server| {
                        server.lost_address = server.address.take();
                        server.tunnel = None;
                        server.playit_off = false;
                    })
                    .map_err(|error| error.to_string())?;
                self.settle(&id).await.map_err(|problem| problem.message)?;
                self.view_of(&id)
            }
            "leave_server_private" => {
                let id = id()?;
                let mut dropped = None;
                self.store()
                    .update(&id, |server| {
                        dropped = server.tunnel.take();
                        server.address = None;
                        server.lost_address = None;
                        server.playit_off = true;
                    })
                    .map_err(|error| error.to_string())?;
                lock(&self.0.addresses).remove(&id);
                self.drop_tunnels(dropped);
                self.0.wake.notify_waiters();
                self.changed(&id);
                self.view_of(&id)
            }
            "check_server_address" => self.check_address(params).await,
            other => Err(format!("A phone can't do {other}.")),
        }
    }

    pub(super) fn drop_tunnels(&self, tunnel: Option<String>) {
        if let (Some(tunnel), Some(secret)) = (tunnel, self.secret()) {
            tokio::spawn(async move {
                let _ = playit::drop_tunnel(&secret, &tunnel).await;
            });
        }
    }

    // ── Linking ──

    /// Begins linking, or carries on with the one that's waiting: playit.gg makes an agent on the
    /// account for every approval, and an account only has room for so many.
    fn link(&self) -> String {
        lock(&self.0.playit.failed).take();
        if let Some(code) = lock(&self.0.playit.linking).clone() {
            return code;
        }
        let code = playit::claim_code();
        let _ = std::fs::create_dir_all(self.playit_file(""));
        let _ = std::fs::write(self.playit_file("linking"), format!("{} {code}", now_ms()));
        self.wait_for_approval(code.clone());
        code
    }

    /// Carries on with a link from before the app closed.
    pub(super) fn resume_link(&self) {
        let Ok(text) = std::fs::read_to_string(self.playit_file("linking")) else { return };
        match text.split_once(' ').and_then(|(at, code)| Some((at.parse::<i64>().ok()?, code.trim()))) {
            Some((at, code)) if now_ms() - at < CLAIM_LASTS_MS => self.wait_for_approval(code.to_string()),
            _ => {
                let _ = std::fs::remove_file(self.playit_file("linking"));
            }
        }
    }

    fn told(&self) {
        (self.0.tell)(json!({ "computer": PHONE, "name": "connections", "payload": {} }));
    }

    fn wait_for_approval(&self, code: String) {
        *lock(&self.0.playit.linking) = Some(code.clone());
        let host = self.clone();
        tokio::spawn(async move {
            let linked = playit::claim(&code, concat!("Wisp ", env!("CARGO_PKG_VERSION")), &|_| {}).await;
            let _ = std::fs::remove_file(host.playit_file("linking"));
            if lock(&host.0.playit.linking).take().is_none() {
                return;
            }
            match linked {
                Ok(secret) => {
                    host.stop_agent().await;
                    let _ = std::fs::remove_file(host.playit_file("name"));
                    if let Err(error) = std::fs::write(host.playit_file("agent-secret"), secret) {
                        *lock(&host.0.playit.failed) = Some(format!("Couldn't keep playit's key on this phone: {error}"));
                    } else {
                        *lock(&host.0.playit.state) = State::default();
                        host.note(None, Level::Info, "playit", "Linked to playit.gg: servers on this phone get their addresses by themselves.");
                        host.0.wake.notify_waiters();
                    }
                }
                Err(error) => {
                    host.note(None, Level::Warn, "playit", &format!("Linking didn't work: {error}"));
                    *lock(&host.0.playit.failed) = Some(error.to_string());
                }
            }
            host.told();
        });
    }

    // ── The agent ──

    async fn stop_agent(&self) {
        if let Some(agent) = self.0.playit.agent.lock().await.take() {
            agent.stop();
        }
    }

    pub(super) async fn servers_stopped(&self) {
        if lock(&self.0.live).is_empty() {
            self.stop_agent().await;
        }
    }

    /// Has the agent going.
    async fn agent_on(&self, secret: &str) -> Result<(), Problem> {
        {
            let mut agent = self.0.playit.agent.lock().await;
            if !agent.as_ref().is_some_and(Agent::running) {
                *agent = Some(Agent::start(secret, self.agent_notes()).await.map_err(|error| problem_of(&error))?);
            }
        }
        self.name_agent(secret);
        Ok(())
    }

    /// Waits for the agent's first connection: until a new link's agent has made one, playit.gg
    /// counts it as too old to have tunnels made for it. Whether it connected.
    async fn introduced(&self, secret: &str) -> bool {
        if self.agent_on(secret).await.is_err() {
            return false;
        }
        for _ in 0..40 {
            if self.0.playit.agent.lock().await.as_ref().is_some_and(Agent::connected) {
                // playit.gg takes a moment to note it.
                tokio::time::sleep(Duration::from_secs(1)).await;
                return true;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        false
    }

    /// Names this phone's agent on playit.gg, once per link, so nobody has to guess which it is.
    fn name_agent(&self, secret: &str) {
        let path = self.playit_file("name");
        if path.is_file() {
            return;
        }
        let (secret, host) = (secret.to_string(), self.clone());
        tokio::spawn(async move {
            if let Ok(name) = playit::name_agent(&secret).await {
                let _ = std::fs::write(path, name);
                host.told();
            }
        });
    }

    fn agent_notes(&self) -> playit::Notes {
        let host = self.clone();
        Arc::new(move |note| {
            let state = |change: &dyn Fn(&mut State)| change(&mut lock(&host.0.playit.state));
            match note {
                AgentNote::Connected => {
                    state(&|state| {
                        state.retry_at = None;
                        state.over_limit = false;
                    });
                    host.note(None, Level::Info, "playit", "Connected to playit.gg.");
                }
                AgentNote::Lost { why, retry_in } => {
                    state(&|state| state.retry_at = Some(now_ms() + retry_in.as_millis() as i64));
                    host.note(None, Level::Warn, "playit", &format!("Lost playit.gg: {why}. Trying again in {} s.", retry_in.as_secs()));
                }
                AgentNote::NotLinked => {
                    state(&|state| state.forgotten = true);
                    host.note(None, Level::Problem, "playit", "playit.gg doesn't know this phone any more. Link it again.");
                    host.0.wake.notify_waiters();
                }
                AgentNote::OverLimit => {
                    state(&|state| state.over_limit = true);
                    host.note(None, Level::Problem, "playit", "Your playit account has more devices linked than its plan allows, so playit switched this phone off. Remove an old one on playit.gg, under Agents.");
                }
                AgentNote::Account { guest, unverified } => state(&|state| (state.guest, state.unverified) = (guest, unverified)),
                AgentNote::TunnelOff { address, reason } => host.note(None, Level::Problem, "playit", &format!("playit turned {address} off: {}.", playit::why_off(&reason))),
                AgentNote::TunnelOn { address } => host.note(None, Level::Info, "playit", &format!("{address} is on again.")),
                AgentNote::Trouble { what, count, .. } => host.note(None, Level::Warn, "playit", &format!("{count}× {what}.")),
                AgentNote::Tunnels(_) => host.0.wake.notify_waiters(),
            }
        })
    }

    // ── A server's address ──

    /// Keeps a running server's address right for as long as it runs.
    pub(super) async fn keep_address_while_live(&self, id: &str) {
        let mut tries = 0;
        while self.is_live(id) {
            let woken = self.0.wake.notified();
            let wants = self.secret().is_some() && self.record(id).is_ok_and(|(server, _)| !server.playit_off);
            let wait = if !wants {
                None
            } else {
                match self.settle(id).await {
                    Ok(()) => {
                        tries = 0;
                        Some(LOOK_EVERY)
                    }
                    Err(problem) => {
                        tries += 1;
                        let wait = retry_in(tries, &problem);
                        if !problem.unlinked {
                            self.next(id, Some(now_ms() + wait.as_millis() as i64));
                        }
                        Some(wait)
                    }
                }
            };
            tokio::select! {
                () = async { match wait { Some(wait) => tokio::time::sleep(wait).await, None => std::future::pending().await } } => {}
                () = woken => tokio::time::sleep(Duration::from_millis(300)).await,
            }
            self.next(id, None);
        }
    }

    fn next(&self, id: &str, at: Option<i64>) {
        let changed = {
            let mut addresses = lock(&self.0.addresses);
            let now = addresses.entry(id.to_string()).or_default();
            std::mem::replace(&mut now.retry_at, at) != at
        };
        if changed {
            self.changed(id);
        }
    }

    /// Asks for a server's address once, and keeps why when it doesn't come.
    async fn settle(&self, id: &str) -> Result<(), Problem> {
        let asking = |by: isize| {
            let mut addresses = lock(&self.0.addresses);
            let now = addresses.entry(id.to_string()).or_default();
            now.asking = now.asking.saturating_add_signed(by);
        };
        asking(1);
        let silent = self.record(id).is_ok_and(|(server, _)| server.address.is_some());
        if !silent {
            self.changed(id);
        }
        let kept = self.keep(id).await;
        asking(-1);
        let before = {
            let mut addresses = lock(&self.0.addresses);
            std::mem::replace(&mut addresses.entry(id.to_string()).or_default().problem, kept.as_ref().err().cloned())
        };
        if let Err(problem) = &kept
            && before.as_ref() != Some(problem)
        {
            self.note(Some(id), Level::Problem, "playit", &format!("No public address yet: {}", problem.message));
        }
        if !silent || kept.is_err() || before.is_some() {
            self.changed(id);
        }
        kept
    }

    async fn keep(&self, id: &str) -> Result<(), Problem> {
        let gone = |message: String| Problem { message, full: false, unlinked: false };
        let (server, _) = self.record(id).map_err(gone)?;
        if server.playit_off || (server.tunnel.is_none() && server.address.as_deref().is_some_and(|address| !is_playit(address))) {
            return Ok(());
        }
        let secret = self.secret().ok_or_else(|| gone("Link Wisp to playit.gg first.".into()))?;
        if self.is_live(id) {
            self.agent_on(&secret).await?;
        }
        let store = self.store();
        let port = store.port_of(id).unwrap_or(core::DEFAULT_PORT);
        let others: Vec<_> = store.list().into_iter().filter(|other| other.id != id).collect();
        let mut stopped: Vec<_> = others.iter().filter(|other| other.tunnel.is_some() && !self.is_live(&other.id)).collect();
        stopped.sort_by_key(|other| other.last_started.unwrap_or(other.created));
        let taken = Taken {
            tunnels: others.iter().filter_map(|other| other.tunnel.clone()).collect(),
            ports: others.iter().filter_map(|other| store.port_of(&other.id)).collect(),
            givable: stopped.iter().filter_map(|other| other.tunnel.clone()).collect(),
            waits: true,
        };
        let ask = || playit::keep_tunnel(&secret, server.tunnel.as_deref(), server.address.as_deref(), &server.name, port, &taken);
        let mut kept = ask().await;
        if kept.as_ref().is_err_and(|failed| matches!(failed.why, PlayitError::TooOld)) && self.introduced(&secret).await {
            kept = ask().await;
        }
        lock(&self.0.playit.state).forgotten = kept.as_ref().is_err_and(|failed| matches!(failed.why, PlayitError::NotLinked));
        self.servers_stopped().await;
        let kept = match kept {
            Ok(kept) => kept,
            Err(not) => {
                if not.old_gone && server.address.is_some() {
                    let _ = store.update(id, |server| {
                        server.lost_address = server.address.take();
                        server.tunnel = None;
                    });
                }
                return Err(problem_of(&not.why));
            }
        };
        if let Some(from) = kept.taken_from.as_deref().and_then(|tunnel| others.iter().find(|other| other.tunnel.as_deref() == Some(tunnel))) {
            let _ = store.update(&from.id, |other| {
                other.address = None;
                other.tunnel = None;
                other.address_went_to = Some(server.name.clone());
            });
            self.note(Some(id), Level::Info, "playit", &format!("The playit account had no room for another address, so {} gave its own to {}. It gets one again when it starts.", from.name, server.name));
            self.changed(&from.id);
        }
        let (address, tunnel) = (kept.tunnel.address, kept.tunnel.id);
        if server.address.as_deref() != Some(address.as_str()) || server.tunnel.as_deref() != Some(tunnel.as_str()) {
            store
                .update(id, |server| {
                    server.address = Some(address.clone());
                    server.tunnel = Some(tunnel);
                    server.address_went_to = None;
                    server.lost_address = None;
                })
                .map_err(|error| gone(error.to_string()))?;
            self.note(Some(id), Level::Info, "playit", &format!("The server's public address is {address}."));
            self.changed(id);
        }
        if let Some(agent) = self.0.playit.agent.lock().await.as_ref().filter(|_| kept.made || kept.moved_from.is_some()) {
            agent.refresh();
        }
        Ok(())
    }
}
