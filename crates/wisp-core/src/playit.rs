//! A public address for a server hosted on this computer, through playit.gg, with nothing to
//! install: playit's own agent runs inside Wisp (feature "playit", tester builds only, until
//! playit agrees in writing to Wisp bundling it).
//!
//! Linking: Wisp makes a claim code and opens playit's claim page, where the player approves this
//! computer (signing in, or carrying on as a guest); Wisp then trades the code for the agent's
//! secret. Each server gets a "Minecraft Java" tunnel (free on playit) to its port here, made
//! through playit's API with that secret, and the agent carries players from the tunnel's address
//! to the server while it runs.

use std::future::Future;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use playit_agent_core::network::origin_lookup::OriginLookup;
use playit_agent_core::network::tcp::tcp_settings::TcpSettings;
use playit_agent_core::network::udp::udp_settings::UdpSettings;
use playit_agent_core::playit_agent::{PlayitAgent, PlayitAgentSettings};
use playit_api_client::PlayitApi;
use playit_api_client::api::{
    AgentRunDataV1, AgentTunnelV1, ApiError, ApiResult, ClaimAgentType, ClaimExchangeError, ClaimSetupError, ClaimSetupResponse, ObjectId, PlayitHttpClient, ReqClaimExchange, ReqClaimSetup, ReqTunnelsUpdate,
};

mod account;
#[cfg(test)]
mod stand_in;

pub use account::{Account, Kind, OnAccount, account, agent_id, agent_name, name_agent};

/// playit's API. Development builds can be pointed at a stand-in (`WISP_PLAYIT_API`), so what
/// Wisp does when an account is full or a link is lost is tried without anyone's account.
fn api_url() -> String {
    #[cfg(test)]
    return stand_in::url();
    #[cfg(all(debug_assertions, not(test)))]
    if let Ok(stand_in) = std::env::var("WISP_PLAYIT_API") {
        return stand_in;
    }
    #[cfg(not(test))]
    "https://api.playit.gg".into()
}

/// How often playit is asked whether something it was told to do is done.
const LOOK_EVERY: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 3000 });
/// A tunnel playit still says there's no room for, this long after it was asked for, when the
/// account does have room: playit looks at waiting ones again only every few minutes, but gives
/// a new one its address at once.
const OVERLOOKED_AFTER_MS: i64 = if cfg!(test) { 0 } else { 20_000 };
/// How long the player has to approve Wisp on playit's page.
const CLAIM_WITHIN: Duration = Duration::from_secs(15 * 60);
/// How often the agent rereads which tunnels it carries.
const REFRESH_EVERY: Duration = Duration::from_secs(30);
/// How long one question to playit.gg may take before it counts as unanswered (nothing waits on
/// it for ever).
const ANSWER_WITHIN: Duration = Duration::from_secs(20);
/// Once the player has approved, how long playit.gg may take to hand over the agent's key.
const KEY_WITHIN: Duration = Duration::from_secs(60);

/// `future`, or Unreachable if playit.gg takes too long to answer.
async fn within<T>(future: impl Future<Output = T>) -> Result<T, PlayitError> {
    tokio::time::timeout(ANSWER_WITHIN, future).await.map_err(|_| PlayitError::silent("it took too long"))
}

#[derive(Debug, thiserror::Error)]
pub enum PlayitError {
    #[error("{0}")]
    Unreachable(String),
    #[error("Linking was turned down on playit.gg.")]
    Rejected,
    #[error("The link to playit.gg ran out of time. Try again.")]
    Expired,
    #[error("playit.gg wouldn't make the tunnel: {0}.")]
    Tunnel(String),
    #[error("playit.gg approved Wisp but didn't hand over its key. If your playit account has no room for another agent, remove an old one on playit.gg (Agents), then link again.")]
    NoKey,
    #[error("{}", full_text(.0.as_deref()))]
    Full(Option<Box<Taking>>),
    #[error("playit.gg wants your account verified before it makes tunnels. Confirm your email on playit.gg, then try again.")]
    Unverified,
    #[error("playit.gg says this copy of its agent is too old. Update Wisp, then try again.")]
    TooOld,
    #[error("playit.gg doesn't know this Wisp any more (the agent was removed on playit.gg, or its account ended). Link it again.")]
    NotLinked,
    #[error("playit.gg answered in a way this Wisp doesn't follow ({0}). Update Wisp; if this is the newest, playit changed something on its side.")]
    Changed(String),
    #[error("The tunnel didn't come up on playit.gg in time. Try again in a minute.")]
    Slow,
    #[error("playit's agent couldn't start: {0}")]
    Agent(String),
}

impl PlayitError {
    /// No answer from playit.gg, and what came instead.
    pub(crate) fn silent(what: impl std::fmt::Display) -> Self {
        PlayitError::Unreachable(format!("playit.gg didn't answer ({what}). Check the internet connection and try again."))
    }
}

/// What takes the room on a full account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Taking {
    pub allowed: u32,
    pub used: u32,
    /// The names of the Minecraft tunnels that have an address.
    pub names: Vec<String>,
}

impl Taking {
    fn on(account: &Account) -> Taking {
        let names = account.tunnels.iter().filter(|tunnel| tunnel.kind == Kind::Minecraft && tunnel.address.is_some()).map(|tunnel| tunnel.name.clone()).collect();
        Taking { allowed: account.allowed, used: account.used, names }
    }
}

/// A full account, in words: what takes the room, from what playit has right now.
fn full_text(taking: Option<&Taking>) -> String {
    let Some(taking) = taking.filter(|taking| taking.allowed > 0) else {
        return "Your playit account has no room for another address. Remove one you don't need, and this server gets its address by itself.".into();
    };
    let (allowed, used) = (taking.allowed, taking.used);
    if used < allowed {
        return format!("playit hasn't noticed there's room again ({used} of {allowed} addresses are used). Wisp keeps asking for this server's.");
    }
    let names = match taking.names.as_slice() {
        [] => String::new(),
        [one] => format!(": {one}"),
        [most @ .., last] => format!(": {} and {last}", most.join(", ")),
    };
    format!("All {allowed} addresses on your playit account are in use{names}. Remove one you don't need, and this server gets its address by itself.")
}

/// A code for playit's claim page: 10 hex digits, as playit's own agent makes them.
pub fn claim_code() -> String {
    use rand_core::RngCore;
    let mut bytes = [0u8; 5];
    rand_core::OsRng.fill_bytes(&mut bytes);
    crate::launch::hex(&bytes)
}

/// The page where the player approves this computer.
pub fn claim_url(code: &str) -> String {
    format!("https://playit.gg/claim/{code}")
}

/// Where a claim is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimStep {
    /// The page hasn't been opened yet.
    Visit,
    /// Open, waiting for the player to approve.
    Approve,
    Approved,
}

/// Waits for the player to approve this Wisp on playit's claim page, and returns the agent's
/// secret. `version` is how the agent is listed on their account.
pub async fn claim(code: &str, version: &str, step: &(dyn Fn(ClaimStep) + Send + Sync)) -> Result<String, PlayitError> {
    let api = PlayitApi::create(api_url(), None);
    let deadline = Instant::now() + CLAIM_WITHIN;
    let mut said = None;
    loop {
        if Instant::now() > deadline {
            return Err(PlayitError::Expired);
        }
        let asked = within(api.claim_setup(ReqClaimSetup { code: code.to_string(), agent_type: ClaimAgentType::SelfManaged, version: version.to_string() })).await;
        let now = match asked {
            Ok(Ok(ClaimSetupResponse::WaitingForUserVisit)) => ClaimStep::Visit,
            Ok(Ok(ClaimSetupResponse::WaitingForUser)) => ClaimStep::Approve,
            Ok(Ok(ClaimSetupResponse::UserAccepted)) => break,
            Ok(Ok(ClaimSetupResponse::UserRejected)) => return Err(PlayitError::Rejected),
            Ok(Err(ApiError::Fail(ClaimSetupError::CodeExpired | ClaimSetupError::InvalidCode))) => return Err(PlayitError::Expired),
            // Offline or slow for a moment: keep waiting.
            _ => said.unwrap_or(ClaimStep::Visit),
        };
        if said != Some(now) {
            step(now);
            said = Some(now);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    step(ClaimStep::Approved);
    // Approved: the key should follow at once. If it doesn't within a minute, something on
    // playit's side stopped it (an account with no room for another agent, say): say so, rather
    // than waiting out the quarter of an hour.
    let key_deadline = Instant::now() + KEY_WITHIN;
    loop {
        match within(api.claim_exchange(ReqClaimExchange { code: code.to_string() })).await {
            Ok(Ok(key)) => return Ok(key.secret_key),
            Ok(Err(ApiError::Fail(ClaimExchangeError::UserRejected))) => return Err(PlayitError::Rejected),
            Ok(Err(ApiError::Fail(ClaimExchangeError::CodeExpired | ClaimExchangeError::CodeNotFound))) => return Err(PlayitError::Expired),
            _ if Instant::now() > key_deadline => return Err(PlayitError::NoKey),
            _ => tokio::time::sleep(Duration::from_secs(2)).await,
        }
    }
}

/// A tunnel the agent carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tunnel {
    pub id: String,
    /// Its name on playit.gg (Wisp names its own "Wisp <server>").
    pub name: String,
    /// What players type: `name.gl.joinmc.link`, say.
    pub address: String,
    pub local_port: u16,
    /// Whether it sends players to this computer itself (127.0.0.1), as Wisp's door expects.
    pub here: bool,
    /// Why playit has it off, if it does.
    pub off_because: Option<String>,
}

fn local_port_of(tunnel: &AgentTunnelV1) -> Option<u16> {
    tunnel.agent_config.fields.iter().find(|field| field.name == "local_port").and_then(|field| field.value.trim().parse().ok())
}

fn tunnels_in(data: &AgentRunDataV1) -> Vec<Tunnel> {
    data.tunnels
        .iter()
        .filter(|tunnel| tunnel.tunnel_type.as_deref() == Some("minecraft-java"))
        .filter_map(|tunnel| {
            Some(Tunnel {
                id: tunnel.id.to_string(),
                name: tunnel.name.clone(),
                address: tunnel.display_address.clone(),
                local_port: local_port_of(tunnel)?,
                here: local_ip_of(tunnel).is_none_or(|ip| ip == "127.0.0.1" || ip == "localhost" || ip == "0.0.0.0"),
                off_because: tunnel.disabled_reason.as_ref().map(|reason| reason.to_string()),
            })
        })
        .collect()
}

/// This computer's UDP tunnels (Wisp makes them for mods with a port of their own, like Simple
/// Voice Chat). Their address has the port in it: `name.ply.gg:41234`.
fn udp_tunnels_in(data: &AgentRunDataV1) -> Vec<Tunnel> {
    data.tunnels
        .iter()
        .filter(|tunnel| matches!(tunnel.port_type, playit_api_client::api::PortType::Udp) && tunnel.tunnel_type.is_none())
        .filter_map(|tunnel| {
            Some(Tunnel {
                id: tunnel.id.to_string(),
                name: tunnel.name.clone(),
                address: tunnel.display_address.clone(),
                local_port: local_port_of(tunnel)?,
                here: local_ip_of(tunnel).is_none_or(|ip| ip == "127.0.0.1" || ip == "localhost" || ip == "0.0.0.0"),
                off_because: tunnel.disabled_reason.as_ref().map(|reason| reason.to_string()),
            })
        })
        .collect()
}

/// This computer's tunnels for phones (Bedrock players, through Geyser). Their address on record is
/// the raw one; players type the tunnel's name instead (see `PhoneTunnel`).
fn phone_tunnels_in(data: &AgentRunDataV1) -> Vec<Tunnel> {
    data.tunnels
        .iter()
        .filter(|tunnel| tunnel.tunnel_type.as_deref() == Some("nethernet"))
        .filter_map(|tunnel| {
            Some(Tunnel {
                id: tunnel.id.to_string(),
                name: tunnel.name.clone(),
                address: tunnel.display_address.clone(),
                local_port: local_port_of(tunnel)?,
                here: local_ip_of(tunnel).is_none_or(|ip| ip == "127.0.0.1" || ip == "localhost" || ip == "0.0.0.0"),
                off_because: tunnel.disabled_reason.as_ref().map(|reason| reason.to_string()),
            })
        })
        .collect()
}

async fn run_data(api: &PlayitApi) -> Result<AgentRunDataV1, PlayitError> {
    within(api.v1_agents_rundata()).await?.map_err(|error| match error {
        playit_api_client::api::ApiErrorNoFail::ApiError(answer) => turned_down(&answer),
        other => PlayitError::silent(other),
    })
}

/// What playit.gg turning a request down means: only a key it no longer takes is a lost link.
/// Anything else (it says it's down, or it answers in a way this agent doesn't follow) says so,
/// so a change on playit's side doesn't read as "link again" when linking again wouldn't help.
fn turned_down(answer: &playit_api_client::api::ApiResponseError) -> PlayitError {
    use playit_api_client::api::{ApiResponseError, AuthError};
    match answer {
        ApiResponseError::Auth(AuthError::InvalidAgentKey | AuthError::InvalidApiKey | AuthError::SessionExpired | AuthError::AuthRequired) => PlayitError::NotLinked,
        ApiResponseError::Internal(_) => PlayitError::Unreachable("playit.gg has a problem of its own right now. It's not your server or your internet; it usually passes in a few minutes.".into()),
        other => PlayitError::Changed(format!("{other:?}")),
    }
}

/// Whether playit.gg still knows this computer's agent (it may have been removed there, or a
/// guest account ended). Unreachable when it can't be asked.
pub async fn check(secret: &str) -> Result<(), PlayitError> {
    run_data(&PlayitApi::create(api_url(), Some(secret.to_string()))).await.map(|_| ())
}

/// What a refusal to make a tunnel means for the player. By name, not by the client's own list of
/// them: playit adds new ones, and one the list doesn't have would read as no answer at all.
fn refused(reason: &str) -> PlayitError {
    match reason {
        "RequiresPlayitPremium" | "PublicPortRequiresPlayitPremium" | "RegionRequiresPlayitPremium" => PlayitError::Full(None),
        "RequiresVerifiedAccount" => PlayitError::Unverified,
        "AgentNotFound" | "InvalidAgentId" => PlayitError::NotLinked,
        "AgentVersionTooOld" => PlayitError::TooOld,
        other => PlayitError::Tunnel(other.to_string()),
    }
}

/// A tunnel this server can have when the account has no room for another: one of Wisp's own
/// that no server holds or uses, else the stopped server's unused longest (`true` with it: it
/// was that server's). Tunnels the player made themself are never taken.
fn pick_spare(tunnels: &[Tunnel], taken: &Taken) -> Option<(String, bool)> {
    let wisps = || tunnels.iter().filter(|tunnel| tunnel.name.starts_with("Wisp "));
    if let Some(free) = wisps().find(|tunnel| !taken.tunnels.contains(&tunnel.id) && !taken.givable.contains(&tunnel.id) && !taken.ports.contains(&tunnel.local_port)) {
        return Some((free.id.clone(), false));
    }
    taken.givable.iter().find(|id| tunnels.iter().any(|tunnel| &tunnel.id == *id)).map(|id| (id.clone(), true))
}

/// The Minecraft tunnels this computer's agent carries.
pub async fn tunnels(secret: &str) -> Result<Vec<Tunnel>, PlayitError> {
    let api = PlayitApi::create(api_url(), Some(secret.to_string()));
    Ok(tunnels_in(&run_data(&api).await?))
}

/// What the other servers here hold: their tunnels and ports aren't this one's to take.
#[derive(Debug, Clone, Default)]
pub struct Taken {
    pub tunnels: Vec<String>,
    pub ports: Vec<u16>,
    /// Tunnels of servers that aren't running, the one unused longest first: when the account
    /// has no room for another, the first of these is given to this server.
    pub givable: Vec<String>,
    /// Leave a tunnel the account has no room for yet waiting on playit, which gives it its
    /// address once there's room. Otherwise it's taken back, so it isn't in another's way.
    pub waits: bool,
}

/// A server's tunnel, as `keep_tunnel` left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub tunnel: Tunnel,
    /// It pointed at another port here, and now points at the server's.
    pub moved_from: Option<u16>,
    /// It's a new tunnel (the server's old one was gone), with a new address.
    pub made: bool,
    /// The account had no room for another, so this tunnel was taken from the stopped server
    /// that held it (that server has no address now).
    pub taken_from: Option<String>,
}

fn update_failed<E: std::fmt::Debug>(error: ApiError<playit_api_client::api::UpdateError, E>) -> PlayitError {
    match error {
        ApiError::Fail(reason) => PlayitError::Tunnel(format!("{reason:?}")),
        ApiError::ApiError(answer) => turned_down(&answer),
        ApiError::ClientError(error) => PlayitError::silent(format!("{error:?}")),
    }
}

/// Points tunnel `id` at `local_port` on this computer (and at this computer's agent).
async fn point(api: &PlayitApi, data: &AgentRunDataV1, id: uuid::Uuid, local_port: u16) -> Result<(), PlayitError> {
    let request = ReqTunnelsUpdate { tunnel_id: id, local_ip: Ipv4Addr::LOCALHOST.into(), local_port: Some(local_port), agent_id: Some(data.agent_id), enabled: true };
    within(api.tunnels_update(request)).await?.map_err(update_failed)
}

/// Where a tunnel sends players here: its local address, when it's set.
fn local_ip_of(tunnel: &AgentTunnelV1) -> Option<String> {
    tunnel.agent_config.fields.iter().find(|field| field.name == "local_ip").map(|field| field.value.trim().to_string())
}

/// What to do about a server's tunnel, from the tunnels this computer's agent has.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Plan {
    /// Its tunnel is right as it is.
    Keep(Tunnel),
    /// Its tunnel points at another port (or not at this computer): point it at the server's.
    Point { id: String, from: Option<u16> },
    /// Its tunnel isn't this agent's: try to bring it over, else make one.
    Recover(String),
    /// A tunnel to the server's port that no other server holds: it becomes the server's.
    Adopt(Tunnel),
    /// Make one.
    Make,
}

fn plan(tunnels: &[Tunnel], tunnel_id: Option<&str>, address: Option<&str>, local_port: u16, taken: &Taken) -> Plan {
    let others = |id: &str| taken.tunnels.iter().any(|taken| taken == id);
    let same = |one: &str, other: &str| one.trim().trim_end_matches('.').eq_ignore_ascii_case(other.trim().trim_end_matches('.'));
    // No id on record: the tunnel with the server's address is its own.
    let by_address = || address.and_then(|address| tunnels.iter().find(|tunnel| !others(&tunnel.id) && same(&tunnel.address, address))).map(|tunnel| tunnel.id.as_str());
    if let Some(id) = tunnel_id.or_else(by_address) {
        return match tunnels.iter().find(|tunnel| tunnel.id == id) {
            Some(tunnel) if tunnel.local_port == local_port && tunnel.here && !tunnel.address.is_empty() => Plan::Keep(tunnel.clone()),
            Some(tunnel) => Plan::Point { id: id.to_string(), from: Some(tunnel.local_port) },
            None => Plan::Recover(id.to_string()),
        };
    }
    match tunnels.iter().find(|tunnel| tunnel.local_port == local_port && tunnel.here && !others(&tunnel.id) && !tunnel.address.is_empty()) {
        Some(tunnel) => Plan::Adopt(tunnel.clone()),
        None => Plan::Make,
    }
}

/// Waits for the tunnel `matches` picks to show up in playit's answer with an address.
async fn appeared(api: &PlayitApi, within: Duration, matches: impl Fn(&Tunnel) -> bool) -> Result<Tunnel, PlayitError> {
    appeared_in(api, within, tunnels_in, matches).await
}

/// As `appeared`, among the tunnels `list` picks out.
async fn appeared_in(api: &PlayitApi, within: Duration, list: fn(&AgentRunDataV1) -> Vec<Tunnel>, matches: impl Fn(&Tunnel) -> bool) -> Result<Tunnel, PlayitError> {
    let deadline = Instant::now() + within;
    loop {
        if let Ok(data) = run_data(api).await
            && let Some(tunnel) = list(&data).into_iter().find(|tunnel| matches(tunnel) && !tunnel.address.is_empty())
        {
            return Ok(tunnel);
        }
        if Instant::now() >= deadline {
            return Err(PlayitError::Slow);
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// What a new tunnel is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Carries {
    Minecraft,
    /// A UDP port of its own (voice chat).
    Udp,
    /// Phones, tablets and Windows' own Minecraft, through Geyser.
    Phones,
}

/// What playit is told a UDP tunnel is for: it wants to know for any that isn't a game it lists.
const UDP_FOR: &str = "Simple Voice Chat, a voice chat mod for Minecraft";

/// Asking playit for a new tunnel, the way it asks since December 2026 (its published clients
/// still send the shape from before, which it answers "failed to parse body"). The shape is the
/// one in playit's own Minecraft plugin (`agentkey_schema.ts`).
fn new_tunnel(agent: uuid::Uuid, carries: Carries, name: &str, local_port: u16) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "protocol": match carries {
            Carries::Minecraft => serde_json::json!({ "type": "tunnel-type", "details": "minecraft-java" }),
            Carries::Phones => serde_json::json!({ "type": "tunnel-type", "details": "nethernet" }),
            Carries::Udp => serde_json::json!({ "type": "raw-ports", "details": { "port_type": "udp", "port_count": 1, "software_description": UDP_FOR } }),
        },
        "origin": { "type": "agent", "data": {
            "agent_id": agent,
            "config": { "fields": [{ "name": "local_ip", "value": "127.0.0.1" }, { "name": "local_port", "value": local_port.to_string() }] },
        } },
        "endpoint": { "type": "region", "details": { "region": "global", "port": null } },
        "enabled": true,
        "firewall_id": null,
    })
}

/// The same, the older way.
fn new_tunnel_older(agent: uuid::Uuid, carries: Carries, name: &str, local_port: u16) -> serde_json::Value {
    let game = match carries {
        Carries::Minecraft => Some("minecraft-java"),
        Carries::Phones => Some("nethernet"),
        Carries::Udp => None,
    };
    serde_json::json!({
        "name": name,
        "tunnel_type": game,
        "tunnel_description": game.is_none().then_some(UDP_FOR),
        "port_type": match carries { Carries::Minecraft => "tcp", Carries::Phones => "both", Carries::Udp => "udp" },
        "port_count": 1,
        "origin": { "type": "agent", "data": { "agent_id": agent, "local_ip": "127.0.0.1", "local_port": local_port } },
        "enabled": true,
        "alloc": null,
        "firewall_id": null,
        "proxy_protocol": null,
    })
}

/// Makes a tunnel to `local_port` on this computer (named `name`, as `tunnel_name` has it); its
/// id. playit has two ways to ask, and has changed both without notice: when it doesn't follow
/// the one (or turns it down for a reason that isn't about the account), nothing was made, and
/// Wisp asks the other way.
async fn create(secret: &str, data: &AgentRunDataV1, carries: Carries, name: &str, local_port: u16) -> Result<String, PlayitError> {
    let client = playit_api_client::http_client::HttpClient::new(api_url(), Some(format!("Agent-Key {}", secret.trim())));
    let ask = async |path: &str, body: serde_json::Value| -> Result<String, PlayitError> {
        let answer: ApiResult<ObjectId, String> = within(client.call(std::panic::Location::caller(), path, body)).await?.map_err(|error| PlayitError::silent(format!("{error:?}")))?;
        match answer {
            ApiResult::Success(made) => Ok(made.id.to_string()),
            ApiResult::Fail(reason) => Err(refused(&reason)),
            ApiResult::Error(answer) => Err(turned_down(&answer)),
        }
    };
    match ask("/v1/tunnels/create", new_tunnel(data.agent_id, carries, name, local_port)).await {
        Err(PlayitError::Changed(_) | PlayitError::Tunnel(_)) => ask("/tunnels/create", new_tunnel_older(data.agent_id, carries, name, local_port)).await,
        answered => answered,
    }
}

/// playit takes plain ASCII names up to a few dozen characters.
fn tunnel_name(name: &str) -> String {
    let plain: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-').take(45).collect();
    plain.trim().to_string()
}

/// A server's tunnel, kept right: the one it had (`tunnel_id`), pointed at `local_port` if it
/// points anywhere else; or, when that one is gone (removed on playit.gg, or this computer was
/// linked again, which makes a new agent), a tunnel to `local_port` no other server holds, or a
/// new one named `name`. When the account has no room for another, one of Wisp's own tunnels no
/// other server holds is pointed here instead.
///
/// `address` is the server's address, which finds its tunnel when Wisp has no id on record for
/// it (servers from before Wisp kept track).
pub async fn keep_tunnel(secret: &str, tunnel_id: Option<&str>, address: Option<&str>, name: &str, local_port: u16, taken: &Taken) -> Result<Kept, NotKept> {
    let mut old_gone = false;
    let kept = keep(secret, tunnel_id, address, name, local_port, taken, &mut old_gone).await;
    kept.map_err(|why| NotKept { why, old_gone })
}

/// Why a server has no tunnel right now.
#[derive(Debug)]
pub struct NotKept {
    pub why: PlayitError,
    /// The address it had reaches nothing any more, so it needs a new one (rather than its own
    /// one checked again later).
    pub old_gone: bool,
}

async fn keep(secret: &str, tunnel_id: Option<&str>, address: Option<&str>, name: &str, local_port: u16, taken: &Taken, old_gone: &mut bool) -> Result<Kept, PlayitError> {
    let api = PlayitApi::create(api_url(), Some(secret.to_string()));
    let data = run_data(&api).await?;
    let id_of = |id: &str| id.parse::<uuid::Uuid>().map_err(|_| PlayitError::Changed(format!("a tunnel id that isn't one: {id}")));
    let named = tunnel_name(&format!("Wisp {name}"));
    let waiting = waiting_for(&data, tunnel_id, &named, taken);
    match plan(&tunnels_in(&data), tunnel_id, address, local_port, taken) {
        Plan::Keep(tunnel) | Plan::Adopt(tunnel) => return Ok(Kept { tunnel, moved_from: None, made: false, taken_from: None }),
        Plan::Point { id, from } => {
            point(&api, &data, id_of(&id)?, local_port).await?;
            let tunnel = appeared(&api, Duration::from_secs(45), |tunnel| tunnel.id == id && tunnel.local_port == local_port).await?;
            return Ok(Kept { tunnel, moved_from: from.filter(|from| *from != local_port), made: false, taken_from: None });
        }
        // Not this agent's any more. On the same account playit may still let it be pointed
        // here, which keeps its address; when it doesn't, a new one follows below.
        Plan::Recover(_) if waiting.is_some() => {}
        Plan::Recover(id) => {
            let brought = match id.parse::<uuid::Uuid>() {
                Ok(uuid) => point(&api, &data, uuid, local_port).await,
                Err(_) => Err(PlayitError::NotLinked),
            };
            match brought {
                Ok(()) => {
                    if let Ok(tunnel) = appeared(&api, Duration::from_secs(30), |tunnel| tunnel.id == id).await {
                        return Ok(Kept { tunnel, moved_from: None, made: false, taken_from: None });
                    }
                }
                // No answer says nothing about the tunnel: never give an address up for that.
                Err(error @ PlayitError::Unreachable(_)) => return Err(error),
                Err(_) => {}
            }
        }
        Plan::Make => {}
    }
    *old_gone = address.is_some();

    // One Wisp asked for before, still waiting for room, is the one to wait for: never a second.
    // Unless there is room now, and playit hasn't looked again: a new one takes its place.
    let waiting = match waiting {
        Some(id) if overlooked(secret, &data, &id).await => {
            drop_tunnel(secret, &id).await?;
            None
        }
        waiting => waiting,
    };
    let asked = match waiting {
        Some(id) => Ok(id),
        None => create(secret, &data, Carries::Minecraft, &named, local_port).await,
    };
    let settled = match asked {
        Ok(id) => settle(&api, &data, &id, local_port, tunnels_in).await.map_err(|error| (error, Some(id))),
        Err(error) => Err((error, None)),
    };
    let (error, pending) = match settled {
        Ok(tunnel) => return Ok(Kept { tunnel, moved_from: None, made: true, taken_from: None }),
        Err(failed) => failed,
    };
    let PlayitError::Full(_) = error else {
        return Err(error);
    };
    // No room: one of Wisp's own that isn't needed right now is pointed here instead.
    let tunnels = tunnels_in(&data);
    let spare = pick_spare(&tunnels, taken);
    if let Some(pending) = &pending
        && (spare.is_some() || !taken.waits)
    {
        let _ = drop_tunnel(secret, pending).await;
    }
    let Some((spare, was_givable)) = spare else {
        // Read again: the player may have made room while this was going.
        return Err(PlayitError::Full(account::account(secret).await.ok().map(|account| Box::new(Taking::on(&account)))));
    };
    point(&api, &data, id_of(&spare)?, local_port).await?;
    let tunnel = appeared(&api, Duration::from_secs(90), |tunnel| tunnel.id == spare && tunnel.local_port == local_port).await?;
    Ok(Kept { tunnel, moved_from: None, made: true, taken_from: was_givable.then_some(spare) })
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |now| now.as_millis() as i64)
}

/// The tunnel already asked for that playit hasn't given an address yet: the one on record, or
/// the one with this server's name that no other server holds.
fn waiting_for(data: &AgentRunDataV1, tunnel_id: Option<&str>, name: &str, taken: &Taken) -> Option<String> {
    let mut waiting = data.pending.iter().map(|pending| (pending.id.to_string(), &pending.name));
    waiting.find(|(id, named)| tunnel_id == Some(id.as_str()) || (*named == name && !taken.tunnels.contains(id))).map(|(id, _)| id)
}

/// Whether playit keeps a tunnel waiting because the account has no room for it ("account over
/// port limit"), rather than because it's still being set up.
fn no_room(status: &str) -> bool {
    status.to_ascii_lowercase().contains("limit")
}

/// Whether playit left the waiting tunnel `id` behind: it says there's no room, but there is.
async fn overlooked(secret: &str, data: &AgentRunDataV1, id: &str) -> bool {
    if !data.pending.iter().any(|pending| pending.id.to_string() == id && no_room(&pending.status_msg)) {
        return false;
    }
    let Ok(account) = account::account(secret).await else {
        return false;
    };
    let made = account.tunnels.iter().find(|tunnel| tunnel.id == id).map_or(0, |tunnel| tunnel.made);
    account.has_room() && now_ms() - made >= OVERLOOKED_AFTER_MS
}

/// Waits for the tunnel `id` to have its address, pointed at `local_port`. Full when playit
/// says the account has no room for it.
async fn settle(api: &PlayitApi, data: &AgentRunDataV1, id: &str, local_port: u16, list: fn(&AgentRunDataV1) -> Vec<Tunnel>) -> Result<Tunnel, PlayitError> {
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut pointed = false;
    loop {
        if let Ok(now) = run_data(api).await {
            if let Some(tunnel) = list(&now).into_iter().find(|tunnel| tunnel.id == id && !tunnel.address.is_empty()) {
                if tunnel.local_port == local_port && tunnel.here {
                    return Ok(tunnel);
                }
                // Asked for when the server had another port.
                if !std::mem::replace(&mut pointed, true)
                    && let Ok(uuid) = id.parse()
                {
                    point(api, data, uuid, local_port).await?;
                }
            } else if now.pending.iter().any(|pending| pending.id.to_string() == id && no_room(&pending.status_msg)) {
                return Err(PlayitError::Full(None));
            }
        }
        if Instant::now() >= deadline {
            return Err(PlayitError::Slow);
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// Keeps a UDP tunnel to `local_port` on this computer (`tunnel_id`: the one made before):
/// pointed back if it moved, made if there's none. For a server mod that players reach on a port
/// of its own, like Simple Voice Chat. `name` names it on playit.gg.
pub async fn keep_udp_tunnel(secret: &str, tunnel_id: Option<&str>, name: &str, local_port: u16) -> Result<Tunnel, PlayitError> {
    let api = PlayitApi::create(api_url(), Some(secret.to_string()));
    let data = run_data(&api).await?;
    let tunnels = udp_tunnels_in(&data);
    if let Some(id) = tunnel_id
        && let Some(tunnel) = tunnels.iter().find(|tunnel| tunnel.id == id)
    {
        if tunnel.local_port == local_port && tunnel.here && !tunnel.address.is_empty() {
            return Ok(tunnel.clone());
        }
        let uuid = id.parse::<uuid::Uuid>().map_err(|_| PlayitError::Changed(format!("a tunnel id that isn't one: {id}")))?;
        point(&api, &data, uuid, local_port).await?;
        return appeared_in(&api, Duration::from_secs(45), udp_tunnels_in, |tunnel| tunnel.id == id && tunnel.local_port == local_port).await;
    }
    if let Some(tunnel) = tunnels.iter().find(|tunnel| tunnel.local_port == local_port && tunnel.here && !tunnel.address.is_empty()) {
        return Ok(tunnel.clone());
    }
    let named = tunnel_name(&format!("Wisp voice {name}"));
    let id = match waiting_for(&data, tunnel_id, &named, &Taken::default()) {
        Some(id) => id,
        None => create(secret, &data, Carries::Udp, &named, local_port).await?,
    };
    match settle(&api, &data, &id, local_port, udp_tunnels_in).await {
        Err(PlayitError::Full(_)) => {
            let _ = drop_tunnel(secret, &id).await;
            Err(PlayitError::Tunnel("your playit account has no room for another UDP tunnel: delete one you don't need on playit.gg, under Tunnels".into()))
        }
        settled => settled,
    }
}

/// A tunnel phones come in through.
#[derive(Clone, PartialEq, Eq)]
pub struct PhoneTunnel {
    pub id: String,
    /// What players type, without a port: they always join on 19132, where playit listens for
    /// the tunnel's name.
    pub host: String,
    /// Lets its holder answer as this tunnel: it goes into Geyser's settings and nowhere else
    /// (never logged, never shown).
    pub token: String,
}

/// Keeps the tunnel phones come in through (playit's "Minecraft Bedrock (NetherNet)") pointed at
/// `local_port`, where Geyser listens: the one made before, or a new one. The token and the name
/// come from playit's list of tunnels, a moment after the tunnel is there.
pub async fn keep_phone_tunnel(secret: &str, tunnel_id: Option<&str>, name: &str, local_port: u16) -> Result<PhoneTunnel, PlayitError> {
    let api = PlayitApi::create(api_url(), Some(secret.to_string()));
    let data = run_data(&api).await?;
    let tunnels = phone_tunnels_in(&data);
    let mine = tunnels.iter().find(|tunnel| tunnel_id == Some(tunnel.id.as_str())).or_else(|| tunnels.iter().find(|tunnel| tunnel.local_port == local_port && tunnel.here));
    let id = match mine {
        Some(tunnel) => {
            if tunnel.local_port != local_port || !tunnel.here {
                let uuid = tunnel.id.parse::<uuid::Uuid>().map_err(|_| PlayitError::Changed(format!("a tunnel id that isn't one: {}", tunnel.id)))?;
                point(&api, &data, uuid, local_port).await?;
            }
            tunnel.id.clone()
        }
        None => {
            let named = tunnel_name(&format!("Wisp phones {name}"));
            let no_room = || PlayitError::Tunnel("your playit account has no room for a tunnel for phones: delete one you don't need on playit.gg, under Tunnels".into());
            let id = match waiting_for(&data, tunnel_id, &named, &Taken::default()) {
                Some(id) => id,
                None => create(secret, &data, Carries::Phones, &named, local_port).await.map_err(|error| if matches!(error, PlayitError::Full(_)) { no_room() } else { error })?,
            };
            match settle(&api, &data, &id, local_port, phone_tunnels_in).await {
                Ok(tunnel) => tunnel.id,
                Err(PlayitError::Full(_)) => {
                    let _ = drop_tunnel(secret, &id).await;
                    return Err(no_room());
                }
                Err(error) => return Err(error),
            }
        }
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some((host, token)) = phone_details(secret, &id).await? {
            return Ok(PhoneTunnel { id, host, token });
        }
        if Instant::now() >= deadline {
            return Err(PlayitError::Slow);
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// A phone tunnel's name and token, from playit's list. (Asked for as plain JSON: playit's
/// published client doesn't know the token yet.)
async fn phone_details(secret: &str, id: &str) -> Result<Option<(String, String)>, PlayitError> {
    let client = playit_api_client::http_client::HttpClient::new(api_url(), Some(format!("Agent-Key {}", secret.trim())));
    let answer: ApiResult<serde_json::Value, ()> =
        within(client.call(std::panic::Location::caller(), "/v1/tunnels/list", serde_json::json!({}))).await?.map_err(|error| PlayitError::silent(format!("{error:?}")))?;
    match answer {
        ApiResult::Success(list) => Ok(phone_details_in(&list, id)),
        ApiResult::Fail(()) => Err(PlayitError::Changed("playit wouldn't list this computer's tunnels".into())),
        ApiResult::Error(answer) => Err(turned_down(&answer)),
    }
}

/// The name players type (the account's own domain first, then playit's name for it), and the token.
fn phone_details_in(list: &serde_json::Value, id: &str) -> Option<(String, String)> {
    let tunnel = list["tunnels"].as_array()?.iter().find(|tunnel| tunnel["id"].as_str() == Some(id))?;
    let token = tunnel["nethernet_token"].as_str().filter(|token| !token.is_empty())?;
    let addresses = tunnel["connect_addresses"].as_array()?;
    let of = |kind: &str, field: &str| addresses.iter().find(|address| address["type"].as_str() == Some(kind)).and_then(|address| address["value"][field].as_str());
    let host = of("domain", "domain").or_else(|| of("auto", "address"))?;
    let host = host.rsplit_once(':').filter(|(_, port)| port.bytes().all(|byte| byte.is_ascii_digit())).map_or(host, |(host, _)| host);
    (!host.is_empty()).then(|| (host.to_string(), token.to_string()))
}

/// Deletes one of this computer's tunnels on playit.gg (its server was deleted, or doesn't want
/// an address any more), so the account has room for another. Gone already counts as done.
pub async fn drop_tunnel(secret: &str, id: &str) -> Result<(), PlayitError> {
    let api = PlayitApi::create(api_url(), Some(secret.to_string()));
    let id = id.parse::<uuid::Uuid>().map_err(|_| PlayitError::Changed(format!("a tunnel id that isn't one: {id}")))?;
    match within(api.tunnels_delete(playit_api_client::api::ReqTunnelsDelete { tunnel_id: id })).await? {
        Ok(()) | Err(ApiError::Fail(playit_api_client::api::DeleteError::TunnelNotFound)) => Ok(()),
        Err(ApiError::ApiError(answer)) => Err(turned_down(&answer)),
        Err(ApiError::ClientError(error)) => Err(PlayitError::silent(format!("{error:?}"))),
    }
}

/// What the agent says about itself, for the connection log and the server's page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentNote {
    /// Connected to playit.gg: players come through the tunnels.
    Connected,
    /// Lost playit.gg (or couldn't reach it): tries again after `retry_in`.
    Lost { why: String, retry_in: Duration },
    /// playit.gg no longer takes this computer's key: linking again is needed. It stops.
    NotLinked,
    /// A tunnel turned off on playit.gg, with playit's reason.
    TunnelOff { address: String, reason: String },
    /// A tunnel that was off is on again.
    TunnelOn { address: String },
    /// Players' connections that went wrong since the last check: what, how often, and whose
    /// side it's most likely on.
    Trouble { what: String, count: u64, here: bool },
    /// The tunnels playit has for this computer, when the agent starts and whenever they change
    /// (an address playit changed, a tunnel pointed elsewhere or removed on playit.gg).
    Tunnels(Vec<Tunnel>),
    /// playit switched this computer off: the account has more computers than its plan allows.
    /// Wisp keeps trying, so it carries on by itself once one is removed on playit.gg.
    OverLimit,
    /// The playit account this computer is linked to: a guest one (playit can end it, which
    /// stops every address) or one whose email isn't confirmed (no new tunnels until it is).
    Account { guest: bool, unverified: bool },
}

fn account_of(data: &AgentRunDataV1) -> AgentNote {
    use playit_api_client::api::AccountStatus;
    let status = data.permissions.account_status;
    AgentNote::Account { guest: status == AccountStatus::Guest, unverified: status == AccountStatus::EmailNotVerified }
}

/// Hears the agent's notes.
pub type Notes = Arc<dyn Fn(AgentNote) + Send + Sync>;

/// The first wait before trying playit.gg again, and the longest.
const FIRST_RETRY: Duration = Duration::from_secs(2);
const LONGEST_RETRY: Duration = Duration::from_secs(60);
/// An agent that ran this long before dropping starts its retries from the first wait again.
const RAN_WELL: Duration = Duration::from_secs(300);

/// playit's agent, carrying players from this computer's tunnels to the servers here. It keeps
/// itself going: when its connection to playit.gg drops (a network change, the computer waking,
/// playit restarting a server), it connects again by itself, waiting a little longer each time
/// it fails, and says so through its notes.
pub struct Agent {
    cancel: tokio_util::sync::CancellationToken,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    connected: Arc<std::sync::atomic::AtomicBool>,
    refresh: Arc<tokio::sync::Notify>,
}

impl Agent {
    /// Starts the agent with this computer's secret. Fails only when playit.gg turns the secret
    /// down or can't be reached at all; a connection that drops later is made again.
    pub async fn start(secret: &str, notes: Notes) -> Result<Self, PlayitError> {
        let api = PlayitApi::create(api_url(), Some(secret.to_string()));
        let lookup = Arc::new(OriginLookup::default());
        let data = run_data(&api).await?;
        lookup.update_from_run_data(&data).await;
        let cancel = tokio_util::sync::CancellationToken::new();
        let connected = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let refresh = Arc::new(tokio::sync::Notify::new());
        let keeping = tokio::spawn(keep_running(secret.to_string(), lookup.clone(), cancel.clone(), notes.clone(), connected.clone()));
        let refreshing = tokio::spawn(keep_refreshing(api, lookup, cancel.clone(), notes, data, refresh.clone()));
        Ok(Self { cancel, tasks: vec![keeping, refreshing], connected, refresh })
    }

    /// Rereads the tunnels now (after one was made or pointed elsewhere), rather than within
    /// half a minute.
    pub fn refresh(&self) {
        self.refresh.notify_one();
    }

    /// Whether it's still going (it stops when playit turns the secret down).
    pub fn running(&self) -> bool {
        self.tasks.first().is_some_and(|task| !task.is_finished())
    }

    /// Whether it's connected to playit.gg right now.
    pub fn connected(&self) -> bool {
        self.connected.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.cancel.cancel();
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// Runs playit's agent, and runs it again whenever it ends or can't connect, until cancelled or
/// playit.gg no longer takes the secret.
async fn keep_running(secret: String, lookup: Arc<OriginLookup>, cancel: tokio_util::sync::CancellationToken, notes: Notes, connected: Arc<std::sync::atomic::AtomicBool>) {
    use std::sync::atomic::Ordering;
    let mut wait = FIRST_RETRY;
    loop {
        let settings = PlayitAgentSettings { api_url: api_url(), secret_key: secret.clone(), tcp_settings: TcpSettings::default(), udp_settings: UdpSettings::default() };
        let made = tokio::select! {
            _ = cancel.cancelled() => return,
            made = tokio::time::timeout(Duration::from_secs(30), PlayitAgent::new(settings, lookup.clone())) => made,
        };
        let why = match made {
            Ok(Ok(agent)) => {
                let stop = agent.cancellation_token();
                connected.store(true, Ordering::SeqCst);
                notes(AgentNote::Connected);
                let started = Instant::now();
                let run = agent.run();
                tokio::pin!(run);
                tokio::select! {
                    _ = &mut run => {}
                    _ = cancel.cancelled() => {
                        stop.cancel();
                        let _ = tokio::time::timeout(Duration::from_secs(6), run).await;
                        connected.store(false, Ordering::SeqCst);
                        return;
                    }
                }
                connected.store(false, Ordering::SeqCst);
                if started.elapsed() > RAN_WELL {
                    wait = FIRST_RETRY;
                }
                "the connection to playit.gg dropped".to_string()
            }
            Ok(Err(error)) => {
                let text = format!("{error:?}");
                if text.contains("OverLimit") {
                    notes(AgentNote::OverLimit);
                    format!("playit switched this computer off: {}", why_off(&text))
                } else {
                    format!("couldn't connect to playit.gg ({text})")
                }
            }
            Err(_) => "playit.gg took too long to answer".to_string(),
        };
        // A secret playit no longer takes won't work however often it's tried.
        if let Err(PlayitError::NotLinked) = check(&secret).await {
            notes(AgentNote::NotLinked);
            return;
        }
        notes(AgentNote::Lost { why, retry_in: wait });
        tokio::select! {
            _ = cancel.cancelled() => return,
            _ = tokio::time::sleep(wait) => {}
        }
        wait = (wait * 2).min(LONGEST_RETRY);
    }
}

/// playit's reason for turning a tunnel (or this computer) off, in words, with what fixes it.
pub fn why_off(reason: &str) -> String {
    let reason_lower = reason.to_ascii_lowercase();
    if reason_lower.contains("agentoverlimit") || reason_lower.contains("agentdisabledoverlimit") {
        "the playit account has more computers linked than its plan allows, so playit switched this one off. Remove a computer you don't use any more on playit.gg (Agents); Wisp picks up again by itself".into()
    } else if reason_lower.contains("portlimit") {
        "the playit account uses more ports than its plan allows. Remove a tunnel you don't use on playit.gg (Tunnels); Wisp moves addresses between your servers by itself".into()
    } else if reason_lower.contains("agentdisabled") {
        "this computer was switched off on playit.gg. Switch it on again there (Agents)".into()
    } else if reason_lower.contains("byuser") || reason_lower.contains("tunneldisabled") {
        "it was switched off on playit.gg. Switch it on again there (Tunnels)".into()
    } else {
        format!("playit says: {reason}")
    }
}

/// The tunnels playit has turned off, by address, with its reasons.
fn off_tunnels(data: &AgentRunDataV1) -> std::collections::BTreeMap<String, String> {
    tunnels_in(data).into_iter().filter_map(|tunnel| Some((tunnel.address, tunnel.off_because?))).collect()
}

/// Keeps the agent's list of tunnels current (a tunnel made since it started works within half a
/// minute, or at once when asked), and tells about the tunnels, those playit turns off, and
/// players' connections that go wrong.
async fn keep_refreshing(api: PlayitApi, lookup: Arc<OriginLookup>, cancel: tokio_util::sync::CancellationToken, notes: Notes, first: AgentRunDataV1, refresh: Arc<tokio::sync::Notify>) {
    let mut off = off_tunnels(&first);
    for (address, reason) in &off {
        notes(AgentNote::TunnelOff { address: address.clone(), reason: reason.clone() });
    }
    let mut known = tunnels_in(&first);
    notes(AgentNote::Tunnels(known.clone()));
    let mut account = account_of(&first);
    notes(account.clone());
    let mut counted = errors_now();
    loop {
        tokio::select! {
            _ = cancel.cancelled() => return,
            _ = tokio::time::sleep(REFRESH_EVERY) => {}
            _ = refresh.notified() => {}
        }
        if let Ok(data) = run_data(&api).await {
            lookup.update_from_run_data(&data).await;
            let tunnels = tunnels_in(&data);
            if tunnels != known {
                notes(AgentNote::Tunnels(tunnels.clone()));
                known = tunnels;
            }
            let now = account_of(&data);
            if now != account {
                notes(now.clone());
                account = now;
            }
            let now = off_tunnels(&data);
            for (address, reason) in &now {
                if off.get(address) != Some(reason) {
                    notes(AgentNote::TunnelOff { address: address.clone(), reason: reason.clone() });
                }
            }
            for address in off.keys().filter(|address| !now.contains_key(*address)) {
                notes(AgentNote::TunnelOn { address: address.clone() });
            }
            off = now;
        }
        let errors = errors_now();
        for (what, count, here) in trouble_since(&counted, &errors) {
            notes(AgentNote::Trouble { what, count, here });
        }
        counted = errors;
    }
}

/// playit's agent's counts of players' connections that went wrong, by kind.
fn errors_now() -> std::collections::BTreeMap<String, u64> {
    let counts = serde_json::to_value(playit_agent_core::network::tcp::tcp_errors::tcp_errors()).unwrap_or_default();
    counts.as_object().map(|counts| counts.iter().filter_map(|(kind, count)| Some((kind.clone(), count.as_u64()?))).collect()).unwrap_or_default()
}

/// What went wrong between two counts, in words: (what, how many, whether it's on this
/// computer's side rather than playit's or the internet's).
fn trouble_since(before: &std::collections::BTreeMap<String, u64>, now: &std::collections::BTreeMap<String, u64>) -> Vec<(String, u64, bool)> {
    let mut grouped: std::collections::BTreeMap<(&str, bool), u64> = std::collections::BTreeMap::new();
    for (kind, count) in now {
        let more = count.saturating_sub(before.get(kind).copied().unwrap_or(0));
        if more == 0 {
            continue;
        }
        let (what, here) = match kind.as_str() {
            "new_client_origin_connect_error" | "new_client_origin_connect_timeout" => ("playit brought a player, but nothing answered on the server's port here (the server may be starting, stopped or crashed)", true),
            "new_client_claim_connect_timeout" | "new_client_claim_connect_error" | "new_client_send_claim_timeout" | "new_client_send_claim_error" | "new_client_claim_expect_timeout" | "new_client_claim_expect_error" => {
                ("a player reached playit, but this computer couldn't pick them up from playit's servers in time (this internet connection, or playit's network, is struggling)", false)
            }
            "new_client_origin_not_found" => ("playit sent a player for a tunnel this Wisp didn't know about yet (it learns new tunnels within half a minute)", true),
            "new_client_rate_limited" => ("too many connections arrived at once, so some were turned away", false),
            "new_client_invalid_port_offset" | "invalid_proto_match" => ("playit sent a connection this agent couldn't place", false),
            _ => continue,
        };
        *grouped.entry((what, here)).or_default() += more;
    }
    grouped.into_iter().map(|((what, here), count)| (what.to_string(), count, here)).collect()
}

impl Drop for Agent {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_key_playit_no_longer_takes_reads_as_a_lost_link() {
        use playit_api_client::api::{ApiResponseError, AuthError};
        assert!(matches!(turned_down(&ApiResponseError::Auth(AuthError::InvalidAgentKey)), PlayitError::NotLinked));
        assert!(matches!(turned_down(&ApiResponseError::Auth(AuthError::SessionExpired)), PlayitError::NotLinked));
        assert!(matches!(turned_down(&ApiResponseError::Validation("a field it wants".into())), PlayitError::Changed(_)));
        assert!(matches!(turned_down(&ApiResponseError::Auth(AuthError::InvalidSignature)), PlayitError::Changed(_)));
    }

    #[test]
    fn players_connections_gone_wrong_read_in_words() {
        let before: std::collections::BTreeMap<String, u64> = [("new_client_origin_connect_error".to_string(), 2), ("new_client_claim_connect_timeout".to_string(), 0)].into();
        let now: std::collections::BTreeMap<String, u64> =
            [("new_client_origin_connect_error".to_string(), 5), ("new_client_origin_connect_timeout".to_string(), 1), ("new_client_claim_connect_timeout".to_string(), 2), ("something_new".to_string(), 9)].into();
        let trouble = trouble_since(&before, &now);
        assert_eq!(trouble.len(), 2);
        let here = trouble.iter().find(|(_, _, here)| *here).unwrap();
        assert_eq!(here.1, 4, "refused and timed out, together");
        assert!(here.0.contains("nothing answered on the server's port"));
        let away = trouble.iter().find(|(_, _, here)| !*here).unwrap();
        assert_eq!(away.1, 2);
        assert!(trouble_since(&now, &now).is_empty());
        // The agent's own counters read as numbers by name.
        assert!(errors_now().contains_key("new_client_origin_connect_error"));
    }

    #[test]
    fn asks_for_a_tunnel_the_way_playit_does_now() {
        let agent = uuid::Uuid::nil();
        let minecraft = new_tunnel(agent, Carries::Minecraft, "Wisp Home", 25568);
        assert_eq!(minecraft["protocol"], serde_json::json!({ "type": "tunnel-type", "details": "minecraft-java" }));
        assert_eq!(minecraft["origin"]["data"]["config"]["fields"][1]["value"], "25568");
        assert_eq!(new_tunnel_older(agent, Carries::Minecraft, "Wisp Home", 25568)["tunnel_description"], serde_json::Value::Null);
        // A UDP tunnel says what it's for, either way (playit turns it down otherwise).
        let phones = new_tunnel(agent, Carries::Phones, "Wisp phones Home", 19132);
        assert_eq!(phones["protocol"], serde_json::json!({ "type": "tunnel-type", "details": "nethernet" }));
        assert_eq!(new_tunnel_older(agent, Carries::Phones, "Wisp phones Home", 19132)["tunnel_type"], "nethernet");

        let voice = new_tunnel(agent, Carries::Udp, "Wisp voice Home", 24454);
        assert_eq!(voice["protocol"]["details"]["port_type"], "udp");
        assert!(!voice["protocol"]["details"]["software_description"].as_str().unwrap().is_empty());
        assert!(!new_tunnel_older(agent, Carries::Udp, "Wisp voice Home", 24454)["tunnel_description"].as_str().unwrap().is_empty());
    }

    #[test]
    fn a_refusal_playit_has_only_just_added_still_says_its_name() {
        assert!(matches!(refused("RequiresVerifiedAccount"), PlayitError::Unverified));
        assert!(matches!(refused("AgentVersionTooOld"), PlayitError::TooOld));
        assert!(matches!(refused("SomethingNewNextYear"), PlayitError::Tunnel(reason) if reason == "SomethingNewNextYear"));
    }

    #[test]
    fn a_full_account_says_what_takes_the_room() {
        // As playit words it.
        assert!(no_room("account over port limit"));
        assert!(!no_room("waiting for allocation"));
        let full = |used, names: &[&str]| PlayitError::Full(Some(Box::new(Taking { allowed: 4, used, names: names.iter().map(|name| name.to_string()).collect() }))).to_string();
        assert_eq!(full(4, &["Wisp Home", "Old", "Test"]), "All 4 addresses on your playit account are in use: Wisp Home, Old and Test. Remove one you don't need, and this server gets its address by itself.");
        // Never "all in use" when they aren't.
        assert_eq!(full(1, &["Wisp Home"]), "playit hasn't noticed there's room again (1 of 4 addresses are used). Wisp keeps asking for this server's.");
        assert!(PlayitError::Full(None).to_string().starts_with("Your playit account has no room"));
    }

    use stand_in::{Stand, stands};

    const ELSEWHERE: &str = "00000000-0000-4000-9000-000000000001";

    /// An account of its own for a test, and its key.
    fn account_with(key: &str, stand: Stand) -> &str {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        stands().insert(key.into(), stand);
        key
    }

    fn wait() -> Taken {
        Taken { waits: true, ..Taken::default() }
    }

    #[tokio::test]
    async fn room_made_on_playit_is_used_at_once() {
        let full = Stand::default().with("A", 1, ELSEWHERE).with("B", 2, ELSEWHERE).with("C", 3, ELSEWHERE).with("D", 4, ELSEWHERE);
        let key = account_with("room", full);
        // Full: it says by what, and leaves one tunnel waiting however often it's asked.
        for _ in 0..3 {
            let failed = keep_tunnel(key, None, None, "Afterworld", 25570, &wait()).await.unwrap_err();
            assert!(matches!(&failed.why, PlayitError::Full(Some(taking)) if taking.used == 4 && taking.names == ["A", "B", "C", "D"]), "{:?}", failed.why);
            assert_eq!(stands()[key].tunnels.len(), 5);
        }
        // The player deletes two there. playit leaves the waiting one waiting, so Wisp asks for
        // another in its place, and doesn't leave the old one behind.
        stands().get_mut(key).unwrap().tunnels.retain(|tunnel| tunnel.name != "A" && tunnel.name != "B");
        let kept = keep_tunnel(key, None, None, "Afterworld", 25570, &wait()).await.unwrap();
        assert_eq!((kept.tunnel.local_port, kept.made), (25570, true));
        assert_eq!(stands()[key].tunnels.iter().filter(|tunnel| tunnel.name == "Wisp Afterworld").count(), 1);
        // Asked again, it's simply kept.
        let again = keep_tunnel(key, Some(&kept.tunnel.id), Some(&kept.tunnel.address), "Afterworld", 25570, &wait()).await.unwrap();
        assert_eq!(again.tunnel, kept.tunnel);
        assert!(!again.made);
    }

    #[tokio::test]
    async fn a_new_link_keeps_the_old_address_when_playit_lets_it() {
        let key = account_with("relinked", Stand::default().with("Wisp Home", 25565, ELSEWHERE));
        let (id, address) = { let stands = stands(); let one = &stands[key].tunnels[0]; (one.id.clone(), one.address.clone().unwrap()) };
        let kept = keep_tunnel(key, Some(&id), Some(&address), "Home", 25565, &wait()).await.unwrap();
        assert_eq!((kept.tunnel.address, kept.made), (address.clone(), false));

        // When playit won't, the server gets another, and Wisp knows the old one is dead.
        let mut stand = Stand::default().with("Wisp Home", 25565, ELSEWHERE);
        (stand.keeps_others, stand.allowed) = (true, 1);
        let key = account_with("relinked-strict", stand);
        let failed = keep_tunnel(key, Some(&id), Some(&address), "Home", 25565, &wait()).await.unwrap_err();
        assert!(failed.old_gone && matches!(failed.why, PlayitError::Full(_)), "{failed:?}");
        stands().get_mut(key).unwrap().allowed = 2;
        let kept = keep_tunnel(key, Some(&id), Some(&address), "Home", 25565, &wait()).await.unwrap();
        assert!(kept.made && kept.tunnel.address != address);
    }

    #[tokio::test]
    async fn an_address_is_never_given_up_because_playit_is_down() {
        let key = account_with("down", Stand { down: true, ..Stand::default().with("Wisp Home", 25565, ELSEWHERE) });
        let failed = keep_tunnel(key, Some("00000000-0000-4000-8000-000000000001"), Some("edu-1.tun.ply.gg"), "Home", 25565, &wait()).await.unwrap_err();
        assert!(!failed.old_gone && matches!(failed.why, PlayitError::Unreachable(_)), "{failed:?}");
        assert_eq!(stands()[key].tunnels.len(), 1);
        let key = account_with("forgotten", Stand { forgotten: true, ..Stand::default() });
        assert!(matches!(keep_tunnel(key, None, None, "Home", 25565, &wait()).await.unwrap_err().why, PlayitError::NotLinked));
        let key = account_with("too-old", Stand { too_old: true, ..Stand::default() });
        assert!(matches!(keep_tunnel(key, None, None, "Home", 25565, &wait()).await.unwrap_err().why, PlayitError::TooOld));
    }

    #[tokio::test]
    async fn the_account_shows_what_takes_its_room() {
        let key = account_with("list", Stand::default().with("Wisp Home", 25565, "a1b20000-0000-4000-9000-000000000000").with("Old", 25566, ELSEWHERE));
        let voice = keep_udp_tunnel(key, None, "Home", 24454).await.unwrap();
        let now = account(key).await.unwrap();
        assert_eq!((now.allowed, now.used, now.has_room()), (4, 2, true), "voice chat has room of its own");
        assert_eq!(now.tunnels[1].agent.as_deref(), Some(ELSEWHERE));
        assert_eq!(now.tunnels[0].address.as_deref(), Some("edu-1.tun.ply.gg"));
        assert_eq!((now.tunnels[2].kind, now.tunnels[2].id.clone()), (Kind::Voice, voice.id));
        assert_eq!(now.tunnels[0].made, 1_798_050_344_878);
        // Named so it can be told from old links on playit.gg.
        assert_eq!(name_agent(key).await.unwrap(), agent_name("a1b242e7-f879"));
        assert!(stands()[key].agent_name.starts_with("Wisp ") && stands()[key].agent_name.ends_with(" a1b2"));
    }

    #[test]
    fn a_tunnel_waiting_for_room_is_never_asked_for_twice() {
        let id = "447c50f0-4d37-4152-bc82-32d873e3e8fb";
        let data: AgentRunDataV1 = serde_json::from_value(serde_json::json!({
            "agent_id": id, "agent_key_id": "0", "account_details": null, "agent_type": "self-managed",
            "tunnels": [], "notices": [],
            "permissions": { "is_self_managed": true, "has_premium": false, "account_status": "verified" },
            "pending": [{ "id": id, "name": "Wisp Playit test", "tunnel_type": "minecraft-java", "tunnel_type_display": "minecraft-java", "port_type": "tcp", "port_count": 1, "status_msg": "account over port limit" }],
        }))
        .unwrap();
        let none = Taken::default();
        assert_eq!(waiting_for(&data, None, &tunnel_name("Wisp Playit test"), &none).as_deref(), Some(id));
        assert_eq!(waiting_for(&data, Some(id), "Wisp Renamed", &none).as_deref(), Some(id));
        assert_eq!(waiting_for(&data, None, "Wisp Another", &none), None);
        // Another server's stays its own.
        assert_eq!(waiting_for(&data, None, "Wisp Playit test", &Taken { tunnels: vec![id.into()], ..Taken::default() }), None);
    }

    fn tunnel(id: &str, port: u16) -> Tunnel {
        Tunnel { id: id.into(), name: format!("Wisp {id}"), address: format!("{id}.gl.joinmc.link"), local_port: port, here: true, off_because: None }
    }

    #[test]
    fn a_servers_tunnel_follows_its_port() {
        let none = Taken::default();
        let tunnels = [tunnel("a", 25565), tunnel("b", 25566)];
        // Right as it is.
        assert_eq!(plan(&tunnels, Some("a"), None, 25565, &none), Plan::Keep(tunnels[0].clone()));
        // The server's port changed (or the tunnel was pointed elsewhere on playit.gg): the same
        // tunnel, so the same address, pointed at the new port.
        assert_eq!(plan(&tunnels, Some("a"), None, 25570, &none), Plan::Point { id: "a".into(), from: Some(25565) });
        // Pointed at another computer on the network: brought back here.
        let away = [Tunnel { here: false, ..tunnel("a", 25565) }];
        assert_eq!(plan(&away, Some("a"), None, 25565, &none), Plan::Point { id: "a".into(), from: Some(25565) });
        // Gone from this agent (linked again since): tried, else a new one.
        assert_eq!(plan(&tunnels, Some("gone"), None, 25565, &none), Plan::Recover("gone".into()));
    }

    #[test]
    fn a_server_without_a_tunnel_takes_only_a_free_one() {
        let tunnels = [tunnel("a", 25565), tunnel("b", 25566)];
        // One to its port nobody holds (made before Wisp kept track) becomes its own.
        assert_eq!(plan(&tunnels, None, None, 25566, &Taken::default()), Plan::Adopt(tunnels[1].clone()));
        // Another server's, though it points at this port too, isn't taken.
        let taken = Taken { tunnels: vec!["b".into()], ..Taken::default() };
        assert_eq!(plan(&tunnels, None, None, 25566, &taken), Plan::Make);
        // Nothing to this port: a new one.
        assert_eq!(plan(&tunnels, None, None, 25600, &Taken::default()), Plan::Make);
        // One still waiting for its address isn't handed out as an address.
        let waiting = [Tunnel { address: String::new(), ..tunnel("c", 25565) }];
        assert_eq!(plan(&waiting, None, None, 25565, &Taken::default()), Plan::Make);
    }

    #[test]
    fn an_address_from_before_finds_its_tunnel_even_on_the_wrong_port() {
        let tunnels = [tunnel("a", 25565)];
        // The server moved to 25566; its old address's tunnel still sends players to 25565. It's
        // pointed at 25566 (same address), not left there while a new one is made.
        assert_eq!(plan(&tunnels, None, Some("A.gl.joinmc.link"), 25566, &Taken::default()), Plan::Point { id: "a".into(), from: Some(25565) });
        // Another server's tunnel isn't taken, whatever address was typed.
        let taken = Taken { tunnels: vec!["a".into()], ..Taken::default() };
        assert_eq!(plan(&tunnels, None, Some("a.gl.joinmc.link"), 25566, &taken), Plan::Make);
        // An address that isn't one of this computer's: a new tunnel.
        assert_eq!(plan(&tunnels, None, Some("old.gl.joinmc.link"), 25566, &Taken::default()), Plan::Make);
    }

    #[test]
    fn a_full_account_takes_the_longest_stopped_servers_tunnel() {
        let mut mine = tunnel("mine", 25600);
        mine.name = "My own tunnel".into();
        let tunnels = [tunnel("a", 25565), tunnel("b", 25566), tunnel("c", 25567), mine];
        // a runs; b and c are stopped, c unused longest.
        let taken = Taken { tunnels: vec!["a".into(), "b".into(), "c".into()], ports: vec![25565, 25566, 25567], givable: vec!["c".into(), "b".into()], waits: false };
        assert_eq!(pick_spare(&tunnels, &taken), Some(("c".into(), true)));
        // One of Wisp's that no server holds goes first, and nobody loses an address.
        let extra = [tunnel("a", 25565), tunnel("loose", 25590), tunnel("c", 25567)];
        assert_eq!(pick_spare(&extra, &taken), Some(("loose".into(), false)));
        // All running: nothing to take, and the player's own tunnel is never taken.
        let running = Taken { tunnels: vec!["a".into(), "b".into(), "c".into()], ports: vec![], ..Taken::default() };
        assert_eq!(pick_spare(&tunnels, &running), None);
    }

    #[test]
    fn playits_reasons_read_in_words() {
        assert!(why_off("AgentOverLimit").contains("more computers"));
        assert!(why_off("ProtoRegisterError(AgentDisabledOverLimit)").contains("more computers"));
        assert!(why_off("OverPortLimit").contains("more ports"));
        assert!(why_off("AgentDisabled").contains("this computer was switched off"));
        assert!(why_off("Something new").contains("Something new"));
    }

    #[test]
    fn makes_claim_codes_like_playits_own() {
        let code = claim_code();
        assert_eq!(code.len(), 10);
        assert!(code.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(code, claim_code());
        assert_eq!(claim_url("0a1b2c3d4e"), "https://playit.gg/claim/0a1b2c3d4e");
    }

    #[test]
    fn phones_get_the_tunnels_name_and_geyser_its_token() {
        let list = serde_json::json!({ "tunnels": [
            { "id": "other", "nethernet_token": "pnx1.1.no", "connect_addresses": [{ "type": "auto", "value": { "address": "other.tun.ply.gg:1" } }] },
            { "id": "mine", "nethernet_token": "pnx1.7.yes", "connect_addresses": [
                { "type": "addr4", "value": { "address": "203.0.113.5:63168" } },
                { "type": "auto", "value": { "address": "paper-lantern.tun.ply.gg:63168" } },
            ] },
            { "id": "waiting", "nethernet_token": null, "connect_addresses": [{ "type": "auto", "value": { "address": "soon.tun.ply.gg" } }] },
        ] });
        assert_eq!(phone_details_in(&list, "mine"), Some(("paper-lantern.tun.ply.gg".into(), "pnx1.7.yes".into())));
        assert_eq!(phone_details_in(&list, "waiting"), None, "no token yet");
        assert_eq!(phone_details_in(&list, "gone"), None);
    }

}
