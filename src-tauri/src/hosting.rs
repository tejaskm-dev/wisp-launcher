//! Servers hosted on this computer, and joining friends' servers.
//!
//! Hosting: a server is set up (the official server software for its loader, downloaded the
//! first time), started, watched (console, who's on), and stopped carefully, with a restore point
//! of its world each time it stops. While it runs, friends can ask to join through the friends
//! channel: Wisp checks they may, lets them in by name, opens the link between the two computers
//! (see wisp_core::tunnel) and hands them the list of the instance's mods.
//!
//! Joining: the friend's Wisp asks, meets the host's computer over the link, makes or updates an
//! instance that matches the server (downloading what Modrinth serves, taking the rest over the
//! link), and starts the game straight into the server through the link. When the game closes,
//! the link closes too.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as SyncMutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;
use wisp_core::hosting::install::{self, PrepareOptions};
use wisp_core::hosting::content;
use wisp_core::hosting::look;
use wisp_core::hosting::mods::{self, SetAside};
use wisp_core::hosting::pack::{self, Pack};
use wisp_core::hosting::players::{self, List};
use wisp_core::hosting::process::{self, ConsoleLine, Exit, RunState, ServerEvent, ServerProcess};
use wisp_core::hosting::properties::Properties;
use wisp_core::hosting::{self as core_hosting, HostedServer, NewServer, ServerStore, world};
use wisp_core::home::{ServerKind, ServerSummary};
use wisp_core::instances::{GAME_DIR, Loader, NewInstance};
use wisp_core::launch::{self, Download, LaunchUpdate, Progress};
use wisp_core::notifications::{Category, Notification, Target};
use wisp_core::servers::ServerAddress;
use wisp_core::snapshots::{NewSnapshot, SnapshotReason, Snapshots, Summary};
use wisp_core::social::{Message, Player, ServerCard};
use wisp_core::tunnel::door::Door;
use wisp_core::tunnel::{self, Endpoint, Keys, Link, Offer, OpenOptions, Reach, Service, Upload};

use crate::connections::{self, ReplyTo, Why};
use crate::library::blocking;
use crate::playit::AddressProblem;
use crate::{Launches, Network, OFFLINE_ACCOUNTS, Paths, SettingsState, now_ms, social};
use wisp_core::netlog::Level;

pub mod address;
pub mod chat;
pub mod moderation;
pub mod phones;
pub mod roles;
pub mod voice;

/// Sent when a hosted server changes: its state, its console, who's on, setting-up progress.
pub const HOSTING_EVENT: &str = "hosting";
/// Sent while joining a friend's server.
pub const JOIN_EVENT: &str = "join";
const GONE: &str = "That server no longer exists.";
const PORT_TAKEN: &str = "Something else on this computer is using the server's port. Change the port in its settings, or close the other program.";
const STOP_FIRST: &str = "Stop the server first.";
/// How long a friend's Wisp waits for the host to answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(40);

/// A server running, or being set up, on this computer.
struct Live {
    /// Set once Java has started.
    process: Option<Arc<ServerProcess>>,
    /// The latest setting-up step, while there's no process yet.
    preparing: Option<LaunchUpdate>,
    /// The link friends come in through, opened when the first one asks.
    link: Option<Arc<Endpoint>>,
    /// Who the server is on links, and whom it lets in (the link and the door share them).
    keys: Keys,
    /// The server's port, where Wisp takes players and passes them on to the server (see
    /// wisp_core::tunnel::door); friends' Wisps come in there too when the link can't form.
    door: Option<Door>,
    service: Arc<Service>,
    /// Friends let in this run (friend codes).
    friends: Vec<String>,
    /// The router's opening for the server's port, when the server asks for one.
    port_mapping: Option<Arc<tunnel::upnp::Mapping>>,
    /// Phones, when it started with them on.
    phones: Option<phones::Running>,
    tasks: Vec<JoinHandle<()>>,
}

impl Live {
    fn preparing(keys: Keys) -> Self {
        Self { process: None, preparing: Some(LaunchUpdate::Checking), link: None, keys, door: None, service: Arc::new(Service::default()), friends: Vec::new(), port_mapping: None, phones: None, tasks: Vec::new() }
    }
}

/// A friend's server this computer is playing on: the link, the game's way into it, and its way
/// to the host's skin server.
struct Joined {
    link: Link,
    /// The direct link's socket (none when joined through a server's address).
    endpoint: Option<Arc<Endpoint>>,
    forwarding: tokio::task::JoinHandle<()>,
    skins: Option<tokio::task::JoinHandle<()>>,
}

/// A Wisp server in a game's own list, met as the game started: this player and their skin are
/// handed in, and its skin server is reachable here, for whenever the player joins it.
struct Ahead {
    link: Link,
    forwarding: tokio::task::JoinHandle<()>,
}

impl Ahead {
    fn close(self) {
        self.forwarding.abort();
        self.link.close();
    }
}

/// What the host said to an ask to join.
pub struct Answer {
    pub offer: Option<Offer>,
    pub server: Option<ServerCard>,
    pub error: Option<String>,
    /// Still starting: ask again in a moment.
    pub starting: bool,
}

#[derive(Default)]
pub struct Hosting {
    live: SyncMutex<HashMap<String, Live>>,
    last_exit: SyncMutex<HashMap<String, (Exit, Option<String>)>>,
    /// Asks to join waiting for the host's answer, by session.
    asks: SyncMutex<HashMap<String, oneshot::Sender<Answer>>>,
    /// How many times each server's code has been announced: a retry gives way to anything newer.
    code_said: SyncMutex<HashMap<String, u64>>,
    /// Friends' servers being played, by the instance playing them.
    joined: SyncMutex<HashMap<String, Joined>>,
    /// Wisp servers in a game's own list, met before it started: by instance, then address.
    ahead: SyncMutex<HashMap<String, HashMap<String, Ahead>>>,
    /// One link set up at a time.
    opening: tokio::sync::Mutex<()>,
    /// Quitting: servers are stopping, then Wisp exits.
    quitting: AtomicBool,
    /// Starts again in a row after Wisp fixed a server that crashed as it loaded, by server.
    fixes: SyncMutex<HashMap<String, u32>>,
    /// What Wisp did, for the console of the server's next start.
    notes: SyncMutex<HashMap<String, Vec<String>>>,
    /// Why a server's playit address couldn't be made or checked, until it can.
    address_problems: SyncMutex<HashMap<String, AddressProblem>>,
    /// Why phones can't come in from anywhere, by server.
    phone_problems: SyncMutex<HashMap<String, String>>,
    /// Servers whose address is being asked of playit right now (how many are asking).
    address_asks: SyncMutex<HashMap<String, usize>>,
    /// Which run of tries for a server's address is the current one: a newer one takes over.
    address_tries: SyncMutex<HashMap<String, u64>>,
    /// When a server's address is asked for again, while it hasn't come.
    address_next: SyncMutex<HashMap<String, i64>>,
    /// Told when something changed that may have fixed the addresses that haven't come.
    address_wake: tokio::sync::Notify,
    /// Servers whose look changed while they ran: when that run started, and the message its next
    /// one starts with.
    look_changed: SyncMutex<HashMap<String, (i64, String)>>,
}

fn lock<T>(mutex: &SyncMutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn store(paths: &Paths) -> ServerStore {
    ServerStore::new(paths.data.join("servers"))
}

/// A server and its folder.
pub(crate) fn record_of(app: &AppHandle, id: &str) -> Result<(HostedServer, PathBuf), String> {
    let store = store(&app.state::<Paths>());
    store.get(id).zip(store.dir_of(id)).ok_or_else(|| GONE.to_string())
}

/// The worlds of this computer's servers.
pub(crate) fn own_worlds(app: &AppHandle) -> Vec<PathBuf> {
    let store = store(&app.state::<Paths>());
    store.list().iter().filter_map(|server| Some(store.dir_of(&server.id)?.join(world::WORLD))).collect()
}

/// Which of this computer's servers an address the game joined is, and its world. (An address on
/// this computer can also be a friend's server that Wisp brings here: the port tells.)
pub(crate) fn own_server(app: &AppHandle, address: &str) -> Option<(String, PathBuf)> {
    use wisp_core::servers::{ServerAddress, address_key};
    let store = store(&app.state::<Paths>());
    let joined = ServerAddress::parse(address).ok()?;
    let here = ["127.0.0.1", "localhost"].contains(&joined.host.as_str());
    let own = store.list().into_iter().find(|server| {
        let same_port = || store.port_of(&server.id) == Some(joined.port.unwrap_or(25565));
        (here && same_port()) || server.address.as_deref().and_then(address_key).is_some_and(|own| Some(own) == address_key(address))
    })?;
    let world = store.dir_of(&own.id)?.join(world::WORLD);
    Some((own.id, world))
}

/// Restore points of servers' worlds, kept apart from the instances' ones.
fn restore_points(paths: &Paths) -> Snapshots {
    Snapshots::new(paths.data.join("servers").join(".restore-points"))
}

fn snapshot_key(id: &str) -> String {
    format!("server:{id}")
}

/// The name of a running server that's played with an instance, if there is one.
pub fn running_on(app: &AppHandle, instance_id: &str) -> Option<String> {
    let running = app.state::<Hosting>().running();
    let store = store(&app.state::<Paths>());
    running.iter().filter_map(|id| store.get(id)).find(|server| server.instance_id.as_deref() == Some(instance_id)).map(|server| server.name)
}

impl Hosting {
    /// The servers that are running, starting or stopping.
    pub fn running(&self) -> Vec<String> {
        lock(&self.live).keys().cloned().collect()
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HostingEvent {
    server_id: String,
    #[serde(flatten)]
    change: Change,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
enum Change {
    /// Something about the server changed: read it again.
    Changed,
    Progress { update: LaunchUpdate },
    Lines { lines: Vec<ConsoleLine> },
    Players { players: Vec<String> },
    Failed { message: String },
    /// Wisp fixed something about the server by itself (and says what).
    Fixed { message: String },
}

fn emit(app: &AppHandle, id: &str, change: Change) {
    let _ = app.emit(HOSTING_EVENT, HostingEvent { server_id: id.to_string(), change });
}

// ── What the screens show ──

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostedView {
    #[serde(flatten)]
    server: HostedServer,
    /// "stopped", "preparing", "starting", "running", "stopping" or "crashed".
    state: &'static str,
    progress: Option<LaunchUpdate>,
    players: Vec<String>,
    max_players: u32,
    port: u16,
    /// Where people on the same network join.
    lan_address: Option<String>,
    /// Where anyone joins, when the router opened the port.
    public_address: Option<String>,
    started_at: Option<i64>,
    ready_at: Option<i64>,
    exit: Option<Exit>,
    /// Why it couldn't start, if it couldn't.
    failure: Option<String>,
    /// The memory it gets (its own setting, or what Wisp picked), and whether Wisp picked it.
    effective_memory_mb: u32,
    automatic_memory: bool,
    /// What Wisp would pick (shown beside your own amount).
    picked_memory_mb: u32,
    mod_count: usize,
    motd: String,
    online_mode: bool,
    whitelist: bool,
    world_exists: bool,
    instance_name: Option<String>,
    /// How players sign in: "mojang" (Microsoft accounts), "wisp" (through Wisp's skin server, in
    /// builds with offline accounts) or "offline" (nobody's checked).
    accounts: &'static str,
    /// Friends let in this run.
    friends_in: Vec<String>,
    /// How friends reach it, once a friend has asked.
    reach: Option<Reach>,
    /// Mods Wisp keeps out of it (they only run in the game).
    set_aside: Vec<SetAside>,
    /// Its join code: anyone with Wisp joins with it.
    code: Option<String>,
    /// Where playit's tunnel sends players on this computer, as playit last said (it should be
    /// `port`; Wisp points it back when it isn't).
    tunnel_port: Option<u16>,
    /// Wisp is asking playit for its address right now.
    address_asking: bool,
    /// Why playit's address couldn't be made or checked the last time Wisp tried.
    address_problem: Option<String>,
    /// That's because the playit account has no room for another address.
    account_full: bool,
    /// When Wisp asks for it again by itself.
    address_retry_at: Option<i64>,
    /// Simple Voice Chat is in its mods or plugins.
    voice_chat: bool,
    /// Phones, once they're turned on.
    phone_play: Option<phones::PhoneView>,
    /// Why this kind of server can't take phones at all.
    phones_cannot: Option<String>,
    /// What phones need to join it, in words, and whether they could on its version now.
    phones_need: String,
    phones_fit: bool,
}

fn state_name(live: Option<&Live>, exit: Option<&Exit>) -> &'static str {
    match live {
        Some(live) => match &live.process {
            None => "preparing",
            Some(process) => match process.state() {
                RunState::Starting => "starting",
                RunState::Running => "running",
                RunState::Stopping => "stopping",
                RunState::Crashed => "crashed",
                RunState::Stopped => "stopped",
            },
        },
        None if exit.is_some_and(|exit| exit.crashed) => "crashed",
        None => "stopped",
    }
}

fn view(app: &AppHandle, server: HostedServer) -> HostedView {
    let paths = app.state::<Paths>();
    let hosting = app.state::<Hosting>();
    let store = store(&paths);
    let dir = store.root().join(&server.id);
    let properties = Properties::read(&dir);
    let port = store.port_of(&server.id).unwrap_or(core_hosting::DEFAULT_PORT);
    let mod_count = core_hosting::mod_count(&dir);
    // Plugin servers count their plugins (their memory still follows their mods: none).
    let shown_count = if server.software.is_some() { content::list(&server, &dir).iter().filter(|item| item.enabled).count() } else { mod_count };
    let picked_memory_mb = core_hosting::automatic_memory_mb(mod_count, wisp_core::device::total_memory_mb());
    let effective_memory_mb = server.memory_mb.unwrap_or(picked_memory_mb);
    let (exit, failure) = lock(&hosting.last_exit).get(&server.id).cloned().map_or((None, None), |(exit, failure)| (Some(exit), failure));
    // Read before the view is put together: a lock taken inside it is held until it's done.
    let address_asking = lock(&hosting.address_asks).contains_key(&server.id);
    let address_problem = lock(&hosting.address_problems).get(&server.id).cloned();
    let address_retry_at = lock(&hosting.address_next).get(&server.id).copied();
    let phone_problem = lock(&hosting.phone_problems).get(&server.id).cloned();
    let (phones_need, phones_fit) = phones::needs(app, &server);
    let live = lock(&hosting.live);
    let current = live.get(&server.id);
    let state = state_name(current, exit.as_ref());
    let process = current.and_then(|live| live.process.clone());
    HostedView {
        state,
        progress: current.and_then(|live| live.preparing.clone()),
        players: process.as_ref().map(|process| process.players()).unwrap_or_default(),
        max_players: properties.get("max-players").and_then(|value| value.trim().parse().ok()).unwrap_or(20),
        port,
        lan_address: tunnel::lan_address().map(|ip| format!("{ip}:{port}")),
        public_address: current.and_then(|live| live.port_mapping.as_ref().map(|mapping| mapping.external().to_string())),
        started_at: process.as_ref().map(|process| process.started_at()),
        ready_at: process.as_ref().and_then(|process| process.ready_at()),
        exit: if current.is_some() { None } else { exit },
        failure: if current.is_some() { None } else { failure },
        effective_memory_mb,
        automatic_memory: server.memory_mb.is_none(),
        picked_memory_mb,
        mod_count: shown_count,
        motd: properties.get("motd").unwrap_or_default().to_string(),
        online_mode: properties.get("online-mode").is_none_or(|value| value.trim() == "true"),
        whitelist: properties.get("white-list").is_some_and(|value| value.trim() == "true"),
        world_exists: dir.join(world::WORLD).join("level.dat").is_file(),
        accounts: match properties.get("online-mode").is_none_or(|value| value.trim() == "true") {
            true if signs_in_through_wisp() => "wisp",
            true => "mojang",
            false => "offline",
        },
        instance_name: server.instance_id.as_deref().and_then(|id| paths.instances().get(id)).map(|instance| instance.name),
        friends_in: current.map(|live| live.friends.clone()).unwrap_or_default(),
        reach: current.and_then(|live| live.link.as_ref().map(|link| link.reach())),
        set_aside: mods::set_aside_list(&dir),
        code: code_of(&dir),
        tunnel_port: server.tunnel.as_deref().and_then(|id| crate::playit::known_tunnels(app).into_iter().find(|tunnel| tunnel.id == id)).map(|tunnel| tunnel.local_port),
        address_asking,
        account_full: address_problem.as_ref().is_some_and(|problem| problem.full),
        address_problem: address_problem.map(|problem| problem.message),
        address_retry_at,
        voice_chat: core_hosting::voice::has_voice_chat(&server, &dir),
        phone_play: phones::seen(app, &server, current, phone_problem),
        phones_cannot: core_hosting::phones::cannot(&server),
        phones_need,
        phones_fit,
        server,
    }
}

// ── Plugins and mods ──

/// A server's plugins or mods.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerContentView {
    /// "plugins", "mods", or nothing for plain Vanilla.
    kind: Option<&'static str>,
    items: Vec<content::ServerItem>,
    /// The instance its mods come from, when it has one (they're changed there).
    instance_name: Option<String>,
    instance_id: Option<String>,
}

fn content_view(app: &AppHandle, server: &HostedServer) -> ServerContentView {
    let dir = store(&app.state::<Paths>()).root().join(&server.id);
    let instance = server.instance_id.as_deref().and_then(|id| app.state::<Paths>().instances().get(id));
    ServerContentView {
        kind: content::folder_of(server),
        items: content::list(server, &dir),
        instance_name: instance.as_ref().map(|instance| instance.name.clone()),
        instance_id: instance.map(|instance| instance.id),
    }
}

#[tauri::command]
pub async fn get_server_content(id: String, app: AppHandle) -> Result<ServerContentView, String> {
    let server = store(&app.state::<Paths>()).get(&id).ok_or(GONE)?;
    Ok(content_view(&app, &server))
}

/// Plugins (or mods) on Modrinth that run on this server: its software and Minecraft version.
#[tauri::command]
pub async fn search_server_content(
    id: String,
    query: String,
    offset: u32,
    sort: Option<wisp_core::modrinth::SearchSort>,
    categories: Option<Vec<String>>,
    app: AppHandle,
) -> Result<wisp_core::modrinth::SearchResults, String> {
    let server = store(&app.state::<Paths>()).get(&id).ok_or(GONE)?;
    let (project_type, loaders) = content::kind_of(&server).ok_or("This server takes neither plugins nor mods.")?;
    let search = wisp_core::modrinth::SearchQuery {
        source: Default::default(),
        query,
        project_type,
        sort: sort.unwrap_or_default(),
        loaders: loaders.iter().map(|loader| loader.to_string()).collect(),
        categories: categories.unwrap_or_default().into_iter().take(8).collect(),
        game_version: Some(server.game_version.clone()),
        // A modded server only wants mods that do something there.
        environment: (project_type == wisp_core::modrinth::ProjectType::Mod).then(|| "server".to_string()),
        offset,
        limit: 24,
    };
    wisp_core::modrinth::search(&app.state::<Network>().client, &search).await.map_err(|error| error.to_string())
}

/// What in the server has a newer build for it on Modrinth.
#[tauri::command]
pub async fn get_server_content_updates(id: String, app: AppHandle) -> Result<Vec<content::Update>, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    content::updates(&app.state::<Network>().client, &server, &dir).await
}

/// Installs newer builds: the ones named, or every one there is.
#[tauri::command]
pub async fn update_server_content(id: String, files: Option<Vec<String>>, app: AppHandle) -> Result<ServerContentView, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    let network = app.state::<Network>();
    let updates = content::updates(&network.client, &server, &dir).await?;
    let mut failed = Vec::new();
    for update in updates.iter().filter(|update| files.as_ref().is_none_or(|files| files.contains(&update.file))) {
        if let Err(error) = content::apply_update(&network.downloads, &server, &dir, update).await {
            failed.push(format!("{}: {error}", update.file));
        }
    }
    emit(&app, &id, Change::Changed);
    if !failed.is_empty() {
        return Err(failed.join(" "));
    }
    Ok(content_view(&app, &server))
}

/// Where an added mod went.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentAdded {
    content: ServerContentView,
    /// "server", or "instance" (the server's instance: players get it too).
    went_to: &'static str,
}

/// Adds a plugin or mod from Modrinth, with what it needs. A server played with an instance takes
/// mods through it (so players get them too), except ones that only run on a server, which go in
/// the server's own folder.
#[tauri::command]
pub async fn install_server_content(id: String, project_id: String, app: AppHandle) -> Result<ContentAdded, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    let network = app.state::<Network>();
    let went_to = match &server.instance_id {
        Some(instance_id) if server.software.is_none() => {
            let details = wisp_core::modrinth::project(&network.client, &project_id).await.map_err(|error| error.to_string())?;
            if details.client_side == "unsupported" {
                content::install(&network.downloads, &server, &dir, &project_id).await?;
                "server"
            } else {
                if crate::library::busy(&app.state::<Launches>(), instance_id) {
                    return Err("Close the game first: it's playing the instance this server's mods come from.".into());
                }
                crate::install_project(instance_id.clone(), project_id.clone(), None, None, app.clone(), app.state(), app.state(), app.state()).await?;
                // A stopped server takes it now; a running one when it next starts.
                if !is_live(&app, &id) {
                    sync_from_instance(&app, &server, &dir).await?;
                }
                "instance"
            }
        }
        _ => {
            content::install(&network.downloads, &server, &dir, &project_id).await?;
            "server"
        }
    };
    emit(&app, &id, Change::Changed);
    Ok(ContentAdded { content: content_view(&app, &server), went_to })
}

/// What a server can run: plain Minecraft, a plugin server, or a mod loader.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Vanilla,
    Paper,
    Purpur,
    Folia,
    Spigot,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl Platform {
    fn parts(self) -> (Loader, Option<wisp_core::hosting::software::Software>) {
        use wisp_core::hosting::software::Software;
        match self {
            Self::Vanilla => (Loader::Vanilla, None),
            Self::Paper => (Loader::Vanilla, Some(Software::Paper)),
            Self::Purpur => (Loader::Vanilla, Some(Software::Purpur)),
            Self::Folia => (Loader::Vanilla, Some(Software::Folia)),
            Self::Spigot => (Loader::Vanilla, Some(Software::Spigot)),
            Self::Fabric => (Loader::Fabric, None),
            Self::Quilt => (Loader::Quilt, None),
            Self::Forge => (Loader::Forge, None),
            Self::NeoForge => (Loader::NeoForge, None),
        }
    }
}

/// Changes what a server runs (its world and settings stay): Paper and its kin for plugins, a mod
/// loader for mods, or plain Minecraft. Set up for it the next time it starts. Not for a server
/// played with an instance: it runs what the instance does.
#[tauri::command]
pub async fn set_server_platform(id: String, platform: Platform, app: AppHandle) -> Result<HostedView, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    if is_live(&app, &id) {
        return Err(STOP_FIRST.into());
    }
    if let Some(instance) = server.instance_id.as_deref().and_then(|instance| app.state::<Paths>().instances().get(instance)) {
        return Err(format!("It runs what {} does: change the instance's loader instead, and the server follows.", instance.name));
    }
    let (loader, software) = platform.parts();
    let client = &app.state::<Network>().client;
    if let Some(software) = software {
        let versions = software.versions(client).await.map_err(|error| format!("Couldn't check {}'s versions: {error}", software.display_name()))?;
        if !versions.is_empty() && !versions.contains(&server.game_version) {
            return Err(format!("{} has no build for Minecraft {} yet.", software.display_name(), server.game_version));
        }
    }
    let loader_version = match loader {
        Loader::Vanilla => None,
        _ if loader == server.loader && server.software.is_none() => server.loader_version.clone(),
        _ => Some(
            wisp_core::loaders::recommended(client, loader, &server.game_version)
                .await
                .map_err(|error| error.to_string())?
                .ok_or(format!("{} has no build for Minecraft {}.", loader.display_name(), server.game_version))?,
        ),
    };
    let server = store
        .update(&id, |server| {
            server.loader = loader;
            server.loader_version = loader_version;
            server.software = software;
        })
        .map_err(|error| error.to_string())?;
    lock(&app.state::<Hosting>().last_exit).remove(&id);
    social::announce_soon(&app);
    emit(&app, &id, Change::Changed);
    Ok(view(&app, server))
}

#[tauri::command]
pub async fn set_server_content_enabled(id: String, file: String, enabled: bool, app: AppHandle) -> Result<ServerContentView, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    content::set_enabled(&server, &dir, &file, enabled).map_err(|error| error.to_string())?;
    let action = if enabled { "Enabled" } else { "Disabled" };
    crate::logs::record(
        wisp_core::applog::LogEntry::new(
            now_ms(),
            wisp_core::applog::LogLevel::Info,
            wisp_core::applog::Category::Mods,
            "hosting::content",
            &format!("{action} server mod/plugin {file} on \"{}\"", server.name),
        )
        .server(Some(&id)),
    );
    emit(&app, &id, Change::Changed);
    Ok(content_view(&app, &server))
}

#[tauri::command]
pub async fn remove_server_content(id: String, file: String, app: AppHandle) -> Result<ServerContentView, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    let path = content::path_of(&server, &dir, &file).ok_or("That's not there anymore.")?;
    blocking(move || crate::library::move_to_trash(&path)).await?;
    content::forget(&dir, &file);
    crate::logs::record(
        wisp_core::applog::LogEntry::new(
            now_ms(),
            wisp_core::applog::LogLevel::Info,
            wisp_core::applog::Category::Mods,
            "hosting::content",
            &format!("Removed server mod/plugin {file} from \"{}\"", server.name),
        )
        .server(Some(&id)),
    );
    emit(&app, &id, Change::Changed);
    Ok(content_view(&app, &server))
}

// ── How it looks in the game's server list ──

/// A server's look: what every player's Multiplayer list shows, whatever they play with.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookView {
    /// The message, with the game's colour codes in it.
    motd: String,
    /// The icon (a PNG data URL), if it has one.
    icon: Option<String>,
    /// Changed since the server started: players see it once it restarts.
    waiting: bool,
}

/// When the run a server is in started, if it's in one.
fn run_started(app: &AppHandle, id: &str) -> Option<i64> {
    lock(&app.state::<Hosting>().live).get(id).and_then(|live| live.process.as_ref().map(|process| process.started_at()))
}

fn look_view(app: &AppHandle, id: &str, dir: &std::path::Path) -> LookView {
    let started = run_started(app, id);
    // A running server may have put its old message back in the file (see `keep_message`): the one
    // that's waiting is the one that counts.
    let changed = lock(&app.state::<Hosting>().look_changed).get(id).cloned();
    LookView {
        waiting: started.is_some() && changed.as_ref().map(|(run, _)| *run) == started,
        motd: changed.map_or_else(|| Properties::read(dir).get("motd").unwrap_or_default().to_string(), |(_, motd)| motd),
        icon: look::icon_of(dir).map(|png| look::png_url(&png)),
    }
}

#[tauri::command]
pub async fn get_server_look(id: String, app: AppHandle) -> Result<LookView, String> {
    let dir = store(&app.state::<Paths>()).dir_of(&id).ok_or(GONE)?;
    Ok(look_view(&app, &id, &dir))
}

fn write_message(dir: &std::path::Path, motd: &str) -> Result<(), String> {
    let mut properties = Properties::read(dir);
    properties.set("motd", motd);
    properties.write(dir).map_err(|error| error.to_string())
}

/// A message changed while the server ran, once more before it starts: a running server writes its
/// whole settings file again when its whitelist is switched, with the message it started with.
fn keep_message(app: &AppHandle, id: &str, dir: &std::path::Path) {
    let changed = lock(&app.state::<Hosting>().look_changed).remove(id);
    if let Some((_, motd)) = changed
        && Properties::read(dir).get("motd") != Some(motd.as_str())
    {
        let _ = write_message(dir, &motd);
    }
}

/// Saves the message and the icon together. A server reads both as it starts.
#[tauri::command]
pub async fn set_server_look(id: String, motd: String, icon: Option<String>, app: AppHandle) -> Result<LookView, String> {
    let dir = store(&app.state::<Paths>()).dir_of(&id).ok_or(GONE)?;
    let motd = motd.trim_end_matches(['\r', '\n']).to_string();
    let (target, message) = (dir.clone(), motd.clone());
    blocking(move || {
        look::set_icon(&target, icon.as_deref())?;
        write_message(&target, &message)
    })
    .await?;
    {
        let started = run_started(&app, &id);
        let hosting = app.state::<Hosting>();
        let mut changed = lock(&hosting.look_changed);
        match started {
            Some(started) => changed.insert(id.clone(), (started, motd)),
            // Not running: the file is what it starts with, and nothing older may replace it.
            None => changed.remove(&id),
        };
    }
    emit(&app, &id, Change::Changed);
    Ok(look_view(&app, &id, &dir))
}

/// Asks for a picture and hands it back as an icon, for the page to show before it's saved.
#[tauri::command]
pub async fn pick_server_icon(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = app.dialog().file().set_title("Server icon").add_filter("Picture", &["png", "jpg", "jpeg", "webp"]).blocking_pick_file();
    let Some(path) = picked.and_then(|file| file.into_path().ok()) else {
        return Ok(None);
    };
    read_server_icon(path).await.map(Some)
}

/// A picture dropped on the page, as an icon.
#[tauri::command]
pub async fn read_server_icon(path: PathBuf) -> Result<String, String> {
    blocking(move || look::icon_from(&path).map(|png| look::png_url(&png))).await
}

/// Minecraft's own letters for the preview, out of a copy of the game that's already here (the
/// server's version first).
#[tauri::command]
pub async fn get_game_letters(version: Option<String>, app: AppHandle) -> Result<Option<look::GameLetters>, String> {
    let versions = app.state::<Paths>().data.join("versions");
    blocking(move || Ok(look::game_letters(&versions, version.as_deref()))).await
}

/// Puts a mod Wisp set aside back in the server (it starts with it from then on).
#[tauri::command]
pub async fn put_back_server_mod(id: String, file: String, app: AppHandle) -> Result<HostedView, String> {
    let store = store(&app.state::<Paths>());
    let dir = store.dir_of(&id).ok_or(GONE)?;
    blocking(move || mods::put_back(&dir, &file).map_err(|error| error.to_string())).await?;
    emit(&app, &id, Change::Changed);
    Ok(view(&app, store.get(&id).ok_or(GONE)?))
}

#[tauri::command]
pub async fn get_hosted_servers(app: AppHandle) -> Result<Vec<HostedView>, String> {
    let servers = store(&app.state::<Paths>()).list();
    Ok(servers.into_iter().map(|server| view(&app, server)).collect())
}

#[tauri::command]
pub async fn get_hosted_server(id: String, app: AppHandle) -> Result<HostedView, String> {
    let server = store(&app.state::<Paths>()).get(&id).ok_or(GONE)?;
    Ok(view(&app, server))
}

// ── Making and changing servers ──

/// A world to bring into a new server: a singleplayer world from an instance.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldSource {
    instance_id: String,
    folder: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateServer {
    name: String,
    game_version: String,
    loader: Loader,
    loader_version: Option<String>,
    /// The instance people play it with: its mods and configs go to the server.
    instance_id: Option<String>,
    world: Option<WorldSource>,
    #[serde(default)]
    properties: Vec<(String, String)>,
    /// The player ticked "I agree to the Minecraft EULA".
    eula: bool,
    /// A plugin server (Paper, Purpur, Folia, Spigot) instead of plain Vanilla.
    #[serde(default)]
    software: Option<wisp_core::hosting::software::Software>,
    /// Who can join: `Some(false)` is friends with Wisp only, so Wisp makes it no public address
    /// by itself (the host can still ask for one on its page).
    #[serde(default)]
    public: Option<bool>,
    /// Its icon in the game's server list (a PNG data URL).
    #[serde(default)]
    list_icon: Option<String>,
}

/// The Minecraft versions a plugin server has builds for, newest first (empty: any release).
#[tauri::command]
pub async fn get_server_software_versions(software: wisp_core::hosting::software::Software, app: AppHandle) -> Result<Vec<String>, String> {
    software.versions(&app.state::<Network>().client).await.map_err(|error| error.to_string())
}

/// Builds where only offline accounts play (developer and tester builds, until Microsoft sign-in)
/// sign players in through Wisp's skin server instead of Mojang's: the server still checks who's
/// joining, and everyone there sees everyone's skin.
fn signs_in_through_wisp() -> bool {
    OFFLINE_ACCOUNTS
}

/// A new server's icon. One that can't be saved never stops the server being made: it starts
/// without, and its page can set one.
fn dress(dir: &std::path::Path, icon: Option<&str>) {
    if let Some(icon) = icon
        && let Err(error) = look::set_icon(dir, Some(icon))
    {
        crate::logs::record(wisp_core::applog::LogEntry::new(
            now_ms(),
            wisp_core::applog::LogLevel::Warn,
            wisp_core::applog::Category::Hosting,
            "hosting::look",
            &format!("A new server was made without its icon: {error}"),
        ));
    }
}

#[tauri::command]
pub async fn create_hosted_server(request: CreateServer, app: AppHandle) -> Result<HostedView, String> {
    if !request.eula {
        return Err("Agree to the Minecraft EULA to host a server.".into());
    }
    let paths = app.state::<Paths>();
    let instances = paths.instances();
    let instance = match &request.instance_id {
        Some(id) => Some(instances.get(id).ok_or("That instance no longer exists.")?),
        None => None,
    };
    // A server made from an instance runs what the instance does.
    let (game_version, loader, loader_version) = match &instance {
        Some(instance) => (instance.game_version.clone(), instance.loader, instance.loader_version.clone()),
        None => (request.game_version.clone(), request.loader, request.loader_version.clone()),
    };
    let loader_version = match (loader, loader_version) {
        (Loader::Vanilla, _) => None,
        (_, Some(version)) => Some(version),
        (_, None) => wisp_core::loaders::recommended(&app.state::<Network>().client, loader, &game_version).await.map_err(|error| error.to_string())?,
    };
    if loader != Loader::Vanilla && loader_version.is_none() {
        return Err(format!("{} has no build for Minecraft {game_version}.", loader.display_name()));
    }
    let mut properties = vec![("online-mode".to_string(), "true".to_string())];
    if signs_in_through_wisp() {
        // Signed chat needs keys only Mojang hands out.
        properties.push(("enforce-secure-profile".to_string(), "false".to_string()));
    }
    properties.extend(request.properties.into_iter().filter(|(key, _)| key != "server-port"));
    let world_source = match &request.world {
        Some(source) => {
            if crate::library::busy(&app.state::<Launches>(), &source.instance_id) {
                return Err("Close the game first: the world is open in it.".into());
            }
            let game_dir = instances.game_dir(&source.instance_id).ok_or("That instance no longer exists.")?;
            Some(wisp_core::worlds::world_dir(&game_dir, &source.folder).ok_or("That world no longer exists.")?)
        }
        None => None,
    };
    let store = store(&paths);
    // A plugin server (Paper and the rest) runs plain Minecraft for players, with no instance's mods.
    let software = request.software.filter(|_| instance.is_none() && loader == Loader::Vanilla);
    let new = NewServer {
        name: request.name,
        game_version,
        loader,
        loader_version,
        instance_id: request.instance_id.clone(),
        icon: instance.as_ref().and_then(|instance| instance.icon.clone()).filter(|icon| icon.starts_with("wisp:")),
        properties,
        software,
    };
    let server = store.create(new, now_ms()).map_err(|error| error.to_string())?;
    let server = store
        .update(&server.id, |server| {
            server.eula = true;
            server.playit_off = request.public == Some(false);
        })
        .map_err(|error| error.to_string())?;
    let dir = store.dir_of(&server.id).ok_or(GONE)?;
    dress(&dir, request.list_icon.as_deref());
    if let Some(instance_dir) = request.instance_id.as_deref().and_then(|id| instances.dir_of(id)) {
        let game_dir = instance_dir.join(GAME_DIR);
        let target = dir.clone();
        blocking(move || pack::copy_configs(&game_dir, &target).map_err(|error| error.to_string())).await?;
    }
    if let Some(source) = world_source {
        let host = paths.accounts().active().map(|account| account.uuid);
        let target = dir.clone();
        blocking(move || world::import(&source, &target, host.as_deref()).map(|_| ()).map_err(|error| format!("Couldn't copy the world: {error}"))).await?;
    }
    let_owner_in(&app, &server.id, &dir).await;
    emit(&app, &server.id, Change::Changed);
    Ok(view(&app, server))
}

/// A server made from a modpack file you have.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerFromPack {
    /// A `.mrpack`, or a CurseForge zip.
    path: String,
    name: String,
    #[serde(default)]
    properties: Vec<(String, String)>,
    eula: bool,
    /// As for any new server: `Some(false)` is friends with Wisp only.
    #[serde(default)]
    public: Option<bool>,
    #[serde(default)]
    list_icon: Option<String>,
}

/// Makes a server from a modpack file: its version and loader now, and on its first start the pack
/// becomes an instance (so players get what it has) and the server runs its server-side mods, with
/// the pack's own server files.
#[tauri::command]
pub async fn create_server_from_modpack(request: ServerFromPack, app: AppHandle) -> Result<HostedView, String> {
    if !request.eula {
        return Err("Agree to the Minecraft EULA to host a server.".into());
    }
    let source = PathBuf::from(&request.path);
    let inspected = {
        let source = source.clone();
        blocking(move || Ok(wisp_core::imports::inspect(&source))).await?
    };
    let summary = inspected.pack.ok_or_else(|| inspected.problem.unwrap_or_else(|| format!("{} isn't a modpack Wisp can read (a .mrpack, or a CurseForge zip).", inspected.file_name)))?;
    let mut properties = vec![("online-mode".to_string(), "true".to_string())];
    if signs_in_through_wisp() {
        properties.push(("enforce-secure-profile".to_string(), "false".to_string()));
    }
    properties.extend(request.properties.into_iter().filter(|(key, _)| key != "server-port"));
    let store = store(&app.state::<Paths>());
    let name = if request.name.trim().is_empty() { summary.name.clone().unwrap_or_else(|| inspected.file_name.clone()) } else { request.name };
    let new = NewServer { name, game_version: summary.game_version.clone(), loader: summary.loader, loader_version: None, instance_id: None, icon: None, properties, software: None };
    let server = store.create(new, now_ms()).map_err(|error| error.to_string())?;
    let dir = store.dir_of(&server.id).ok_or(GONE)?;
    dress(&dir, request.list_icon.as_deref());
    let extension = if inspected.file_name.to_ascii_lowercase().ends_with(".mrpack") { "mrpack" } else { "zip" };
    let kept = format!(".wisp-modpack.{extension}");
    {
        let target = dir.join(&kept);
        blocking(move || std::fs::copy(&source, target).map(|_| ()).map_err(|error| format!("Couldn't keep the modpack: {error}"))).await?;
    }
    let server = store
        .update(&server.id, |server| {
            server.eula = true;
            server.pack_file = Some(kept.clone());
            server.playit_off = request.public == Some(false);
        })
        .map_err(|error| error.to_string())?;
    let_owner_in(&app, &server.id, &dir).await;
    emit(&app, &server.id, Change::Changed);
    Ok(view(&app, server))
}

/// Adds plugin or mod files (and data packs) to a server, picked now or dropped on its page. A
/// server made from an instance takes its mods through the instance.
#[tauri::command]
pub async fn add_server_files(id: String, files: Option<Vec<String>>, app: AppHandle) -> Result<Vec<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    let files: Vec<PathBuf> = match files {
        Some(files) => files.into_iter().map(PathBuf::from).collect(),
        None => app
            .dialog()
            .file()
            .set_title("Add files")
            .add_filter("Plugins, mods and data packs", &["jar", "zip"])
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|file| file.into_path().ok())
            .collect(),
    };
    let paths = app.state::<Paths>();
    let instance = server.instance_id.as_deref().and_then(|instance| Some((paths.instances().get(instance)?, paths.instances().dir_of(instance)?)));
    let network = app.state::<Network>();
    let mut added = Vec::new();
    let mut failed = Vec::new();
    for file in files {
        let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let is_jar = name.to_ascii_lowercase().ends_with(".jar");
        let outcome = match &instance {
            // Mods go into the instance, where players get them too (the server follows it).
            Some((instance, instance_dir)) if is_jar && let Err(error) = crate::instance_page::awake(&app, &instance.id).await => Err(error),
            Some((instance, instance_dir)) if is_jar => wisp_core::imports::add_to_instance(&network.client, instance, instance_dir, &file).await.map(|done| vec![done.content.title]).map_err(|error| error.to_string()),
            _ => {
                let (server, dir) = (server.clone(), dir.clone());
                blocking(move || content::add_file(&server, &dir, &file)).await
            }
        };
        match outcome {
            Ok(names) => added.extend(names),
            Err(error) => failed.push(error),
        }
    }
    emit(&app, &id, Change::Changed);
    if added.is_empty() && !failed.is_empty() {
        return Err(failed.join(" "));
    }
    Ok(added)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerChanges {
    name: Option<String>,
    friends_join: Option<bool>,
    open_port: Option<bool>,
    backups: Option<bool>,
    /// Memory in MB; `automatic_memory` set lets Wisp pick.
    memory_mb: Option<u32>,
    #[serde(default)]
    automatic_memory: bool,
    /// The address people join from anywhere (empty takes it away).
    address: Option<String>,
    start_with_wisp: Option<bool>,
    pictures: Option<bool>,
    /// 0 turns scheduled restarts off.
    restart_every_hours: Option<u32>,
    aikar_flags: Option<bool>,
    /// Empty takes them away.
    jvm_args: Option<String>,
    /// 0 lets Wisp pick.
    java_major: Option<u32>,
}

#[tauri::command]
pub async fn update_hosted_server(id: String, changes: ServerChanges, app: AppHandle) -> Result<HostedView, String> {
    let address = match changes.address.as_deref().map(str::trim) {
        Some("") => Some(None),
        Some(text) => {
            let parsed = wisp_core::servers::ServerAddress::parse(text).map_err(|_| format!("\"{text}\" isn't an address players can join. It looks like play.example.com or 147.185.221.20:25565."))?;
            Some(Some(match parsed.port {
                Some(port) => format!("{}:{port}", parsed.host),
                None => parsed.host,
            }))
        }
        None => None,
    };
    let mut dropped = None;
    let server = store(&app.state::<Paths>())
        .update(&id, |server| {
            if let Some(address) = address {
                // Set or taken away by hand: the player's own, so Wisp leaves it as it is (and
                // makes no playit address by itself) until they ask for one again. Its playit
                // tunnel is deleted, so the account has room for another server's.
                if address != server.address {
                    dropped = server.tunnel.take();
                    server.playit_off = true;
                    server.address_went_to = None;
                    server.lost_address = None;
                }
                server.address = address;
            }
            if let Some(start) = changes.start_with_wisp {
                server.start_with_wisp = start;
            }
            if let Some(pictures) = changes.pictures {
                server.pictures = pictures;
            }
            if let Some(hours) = changes.restart_every_hours {
                server.restart_every_hours = (hours > 0).then_some(hours.min(168));
            }
            if let Some(aikar) = changes.aikar_flags {
                server.aikar_flags = aikar;
            }
            if let Some(args) = &changes.jvm_args {
                let args = args.trim();
                server.jvm_args = (!args.is_empty()).then(|| args.chars().take(2000).collect());
            }
            if let Some(major) = changes.java_major {
                server.java_major = (major > 0).then_some(major);
            }
            if let Some(name) = changes.name {
                server.name = name;
            }
            if let Some(friends_join) = changes.friends_join {
                server.friends_join = friends_join;
            }
            if let Some(open_port) = changes.open_port {
                server.open_port = open_port;
            }
            if let Some(backups) = changes.backups {
                server.backups = backups;
            }
            if changes.automatic_memory {
                server.memory_mb = None;
            } else if let Some(memory) = changes.memory_mb {
                server.memory_mb = Some(memory.clamp(512, 64 * 1024));
            }
        })
        .map_err(|error| error.to_string())?;
    if let Some(tunnel) = dropped {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = crate::playit::drop_tunnel(&app, &tunnel).await;
        });
    }
    // Friends see what they can join, and the code says where it is now.
    social::announce_soon(&app);
    if is_live(&app, &id) {
        announce_code(&app, &id, code_says_now(&app, &id));
    }
    emit(&app, &id, Change::Changed);
    Ok(view(&app, server))
}

fn is_live(app: &AppHandle, id: &str) -> bool {
    lock(&app.state::<Hosting>().live).contains_key(id)
}

/// Whether any server here is running (or getting there).
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub fn any_live(app: &AppHandle) -> bool {
    !lock(&app.state::<Hosting>().live).is_empty()
}

#[tauri::command]
pub async fn delete_hosted_server(id: String, app: AppHandle) -> Result<(), String> {
    if is_live(&app, &id) {
        return Err(STOP_FIRST.into());
    }
    let store = store(&app.state::<Paths>());
    let tunnels: Vec<String> = store.get(&id).map(|server| server.tunnel.into_iter().chain(server.voice.and_then(|voice| voice.tunnel)).chain(server.phones.and_then(|phones| phones.tunnel)).collect()).unwrap_or_default();
    let dir = store.dir_of(&id).ok_or(GONE)?;
    let deleted = store.get(&id);
    blocking(move || crate::library::move_to_trash(&dir)).await?;
    if let Some(server) = deleted {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { moderation::gone(&app, &server).await });
    }
    // Its playit tunnels go too (the game's, voice chat's and phones'), so the account has room for
    // another server's.
    for tunnel in tunnels {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = crate::playit::drop_tunnel(&app, &tunnel).await;
        });
    }
    lock(&app.state::<Hosting>().last_exit).remove(&id);
    chat::deleted(&app, &id);
    emit(&app, &id, Change::Changed);
    Ok(())
}

#[tauri::command]
pub async fn open_server_folder(id: String, app: AppHandle) -> Result<(), String> {
    let dir = store(&app.state::<Paths>()).dir_of(&id).ok_or(GONE)?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|error| error.to_string())
}

// ── Starting and stopping ──

#[tauri::command]
pub async fn start_hosted_server(id: String, app: AppHandle) -> Result<HostedView, String> {
    lock(&app.state::<Hosting>().fixes).remove(&id);
    begin(&app, &id)?;
    let server = store(&app.state::<Paths>()).get(&id).ok_or(GONE)?;
    Ok(view(&app, server))
}

/// Sets the server up and starts it, in the background.
fn begin(app: &AppHandle, id: &str) -> Result<(), String> {
    let paths = app.state::<Paths>();
    let server = store(&paths).get(id).ok_or(GONE)?;
    if !server.eula {
        return Err("Agree to the Minecraft EULA for this server first.".into());
    }
    let keys = Keys::new().map_err(|error| error.to_string())?;
    {
        let hosting = app.state::<Hosting>();
        let mut live = lock(&hosting.live);
        if live.contains_key(id) {
            return Err(format!("{} is already running.", server.name));
        }
        live.insert(id.to_string(), Live::preparing(keys));
        lock(&hosting.last_exit).remove(id);
    }
    let task = {
        let app = app.clone();
        let id = id.to_string();
        tauri::async_runtime::spawn(async move {
            if let Err(message) = start(&app, &id).await {
                let hosting = app.state::<Hosting>();
                lock(&hosting.live).remove(&id);
                chat::ended(&app, &id);
                lock(&hosting.last_exit).insert(id.clone(), (Exit { code: None, crashed: true, reason: None }, Some(message.clone())));
                emit(&app, &id, Change::Failed { message });
                emit(&app, &id, Change::Changed);
            }
        })
    };
    if let Some(live) = lock(&app.state::<Hosting>().live).get_mut(id) {
        live.tasks.push(task);
    }
    emit(app, id, Change::Changed);
    Ok(())
}

/// Installs a server's modpack as an instance (players join with it), points the server at it, and
/// lays out the pack's own server files.
async fn install_pack(app: &AppHandle, id: &str, dir: &std::path::Path, pack_file: &str, report: &(dyn Fn(LaunchUpdate) + Send + Sync)) -> Result<HostedServer, String> {
    use wisp_core::modpack::{self, InstallUpdate};
    let paths = app.state::<Paths>();
    let network = app.state::<Network>();
    let settings = crate::current_settings(&app.state::<SettingsState>());
    let pack = dir.join(pack_file);
    let progress = |update: InstallUpdate| match update {
        InstallUpdate::Downloading { done_bytes, total_bytes, done_files, total_files } => report(LaunchUpdate::Downloading { done_bytes, total_bytes, done_files, total_files }),
        InstallUpdate::Unpacking => report(LaunchUpdate::Installing { loader: "the modpack".into() }),
        _ => {}
    };
    report(LaunchUpdate::Installing { loader: "the modpack".into() });
    let key = wisp_core::curseforge::api_key(&settings.curseforge_api_key);
    let request = modpack::FileRequest { path: &pack, concurrency: settings.concurrent_downloads as usize, now_ms: now_ms(), curseforge_key: key.as_deref() };
    let installed = modpack::install_file(&network.downloads, &paths.instances(), request, &progress).await.map_err(|error| format!("Couldn't set up the modpack: {error}"))?;
    let instance = installed.instance;
    let store = store(&paths);
    let server = store
        .update(id, |server| {
            server.instance_id = Some(instance.id.clone());
            server.game_version = instance.game_version.clone();
            server.loader = instance.loader;
            server.loader_version = instance.loader_version.clone();
            server.pack_file = None;
        })
        .map_err(|error| error.to_string())?;
    let (instance_dir, target, pack_path) = (paths.instances().dir_of(&instance.id).ok_or(GONE)?, dir.to_path_buf(), pack.clone());
    blocking(move || {
        pack::copy_configs(&instance_dir.join(GAME_DIR), &target).map_err(|error| error.to_string())?;
        pack::apply_server_overrides(&pack_path, &target).map_err(|error| error.to_string())?;
        let _ = std::fs::remove_file(&pack_path);
        Ok(())
    })
    .await?;
    social::announce_soon(app);
    Ok(server)
}

/// The SHA-1s of files Modrinth says never run on a server. None when it can't be asked.
async fn client_only(network: &Network, shareable: &[wisp_core::inventory::Shareable]) -> Option<HashSet<String>> {
    let ids: Vec<String> = shareable.iter().filter_map(|file| file.project_id.clone()).collect::<HashSet<_>>().into_iter().collect();
    let projects = match wisp_core::modrinth::projects(&network.client, &ids).await {
        Ok(projects) => projects,
        Err(_) => {
            tokio::time::sleep(Duration::from_secs(2)).await;
            wisp_core::modrinth::projects(&network.client, &ids).await.ok()?
        }
    };
    let unsupported: HashSet<String> = projects.into_iter().filter(|project| project.server_side == "unsupported").map(|project| project.id).collect();
    Some(shareable.iter().filter(|file| file.project_id.as_ref().is_some_and(|id| unsupported.contains(id))).map(|file| file.sha1.clone()).collect())
}

/// Brings the server's mods in line with its instance's (when it has one): what runs on a server
/// is copied in, what the instance dropped is taken out, the server's own mods stay.
async fn sync_from_instance(app: &AppHandle, server: &HostedServer, dir: &std::path::Path) -> Result<(), String> {
    let paths = app.state::<Paths>();
    let network = app.state::<Network>();
    let Some(instance_dir) = server.instance_id.as_deref().and_then(|instance| paths.instances().dir_of(instance)) else {
        return Ok(());
    };
    // Resting: its mods come back first, or the server would lose them too.
    if let Some(instance) = server.instance_id.as_deref().filter(|_| wisp_core::resting::is_resting(&instance_dir)) {
        emit(app, &server.id, Change::Progress { update: LaunchUpdate::Fixing { message: "Bringing its mods back…".into() } });
        crate::instance_page::awake(app, instance).await?;
    }
    let scan = crate::instance_page::scanned(&network, &instance_dir).await?;
    let shareable = scan.shareable();
    // Left out: what Modrinth says never runs on a server and what crashed this one, but not
    // what this server turned out to need.
    let told = if scan.unasked() { None } else { client_only(&network, &shareable).await };
    let mut client_only = match told {
        Some(client_only) => client_only,
        // Not reached: the server keeps the mods it has, but for those that stop a server from
        // starting. Copying the rest unseen would crash it.
        None => {
            let has = pack::copied_mods(dir);
            netlog(app, Some(&server.id), Level::Warn, "mods", "Modrinth couldn't be asked which mods run on a server, so Wisp kept the ones it has and went by what it knows itself.");
            if has.is_empty() && !shareable.is_empty() {
                return Err("Wisp couldn't ask Modrinth which of these mods run on a server. Check your internet, then start it again.".into());
            }
            let (mods_dir, files) = (instance_dir.join(GAME_DIR), shareable.clone());
            blocking(move || Ok(files.iter().filter(|file| !has.contains(&file.path) || wisp_core::doctor::only_draws(&mods_dir.join(&file.path))).map(|file| file.sha1.clone()).collect::<HashSet<_>>())).await?
        }
    };
    client_only.extend(mods::set_aside_hashes(dir));
    for needed in mods::needed_hashes(dir) {
        client_only.remove(&needed);
    }
    let game_dir = instance_dir.join(GAME_DIR);
    let target = dir.to_path_buf();
    blocking(move || pack::sync_server_mods(&game_dir, &target, &shareable, &client_only).map(|_| ()).map_err(|error| format!("Couldn't copy the instance's mods: {error}"))).await
}

/// The most missing mods looked for before one start: each is a few requests to Modrinth.
const MISSING_PER_START: usize = 6;

/// Fetches from Modrinth the mods the server's mods need and don't have (a library left out of
/// a pack, a dependency of one added by hand), into the server's own mods folder. Each guess is
/// read before it's kept, so only the mod that really answers to the id comes in. One Modrinth
/// doesn't have is looked for again a day later, not on every start. Offline: it starts as it is.
async fn fetch_missing_mods(app: &AppHandle, id: &str, server: &HostedServer, dir: &std::path::Path) {
    if server.software.is_some() || server.loader == wisp_core::instances::Loader::Vanilla {
        return;
    }
    let (read_dir, loader, game_version, loader_version) = (dir.to_path_buf(), server.loader, server.game_version.clone(), server.loader_version.clone());
    let Ok(missing) = blocking(move || Ok(wisp_core::doctor::missing_on_server(&read_dir, loader, &game_version, loader_version.as_deref()))).await else {
        return;
    };
    let network = app.state::<Network>();
    // What Wisp fetched before it knew that a mod can need another only in the game.
    let (extras_dir, fetched) = (dir.to_path_buf(), content::list(server, dir).into_iter().filter(|item| item.project_id.is_some() && !item.from_instance).map(|item| item.file).collect::<HashSet<_>>());
    if let Ok(extras) = blocking(move || Ok(wisp_core::doctor::only_for_the_game(&extras_dir, loader))).await {
        for (file, name) in extras.into_iter().filter(|(file, _)| fetched.contains(file)) {
            if mods::set_aside(dir, &file, &name, now_ms()).is_ok() {
                netlog(app, Some(id), Level::Info, "mods", &format!("Set {name} aside: the server's mods need it only in the game."));
            }
        }
    }
    for wanted in missing.into_iter().filter(|wanted| !wisp_core::doctor::draws_only_id(wanted)).take(MISSING_PER_START) {
        let key = format!("{} {}|{wanted}", server.loader.display_name(), server.game_version);
        if wisp_core::doctor::missed_lately(dir, &key) {
            continue;
        }
        match wisp_core::doctor::project_providing(&network.client, server.loader, &server.game_version, &wanted).await {
            Ok(Some(project)) => match content::install(&network.downloads, server, dir, &project).await {
                Ok(added) if !added.is_empty() => {
                    wisp_core::doctor::remember_miss(dir, &key, false);
                    netlog(app, Some(id), Level::Info, "mods", &format!("Added {} from Modrinth: the server's mods need {wanted}.", added.join(", ")));
                }
                Ok(_) => {}
                Err(problem) => netlog(app, Some(id), Level::Warn, "mods", &format!("The server's mods need {wanted}, and getting it from Modrinth failed: {problem}")),
            },
            Ok(None) => {
                wisp_core::doctor::remember_miss(dir, &key, true);
                netlog(app, Some(id), Level::Warn, "mods", &format!("The server's mods need {wanted}, which Modrinth doesn't have for {} {}.", server.loader.display_name(), server.game_version));
            }
            // Offline, or Modrinth is down: the start goes on, and the crash check has another go.
            Err(wisp_core::doctor::Unreachable) => return,
        }
    }
}

async fn start(app: &AppHandle, id: &str) -> Result<(), String> {
    let paths = app.state::<Paths>();
    let network = app.state::<Network>();
    let store = store(&paths);
    let server = store.get(id).ok_or(GONE)?;
    let dir = store.dir_of(id).ok_or(GONE)?;
    let report = {
        let app = app.clone();
        let id = id.to_string();
        move |update: LaunchUpdate| {
            if let Some(live) = lock(&app.state::<Hosting>().live).get_mut(&id) {
                live.preparing = Some(update.clone());
            }
            emit(&app, &id, Change::Progress { update });
        }
    };
    // Made from a modpack: on its first start, the pack becomes the instance it runs.
    let server = match (&server.pack_file, &server.instance_id) {
        (Some(pack_file), None) => install_pack(app, id, &dir, pack_file, &report).await?,
        _ => server,
    };
    // The server runs what its instance has (minus what only runs in the game).
    sync_from_instance(app, &server, &dir).await?;
    // And what those mods need that isn't there, from Modrinth, before it can crash over it.
    fetch_missing_mods(app, id, &server, &dir).await;
    if pack::let_c2me_go_on(&dir).unwrap_or(false) {
        netlog(app, Some(id), Level::Info, "mods", "Set C2ME to warn instead of stopping the server while it makes the world.");
    }
    let settings = crate::current_settings(&app.state::<SettingsState>());
    let java_paths: HashMap<u32, PathBuf> = settings.java_paths.iter().filter_map(|(major, path)| Some((major.parse().ok()?, PathBuf::from(path)))).collect();
    let memory_mb = server.memory_mb.unwrap_or_else(|| core_hosting::automatic_memory_mb(core_hosting::mod_count(&dir), wisp_core::device::total_memory_mb()));
    let concurrency = settings.concurrent_downloads as usize;
    // Players sign in through the skin server in builds with offline accounts: the server asks it
    // who's joining (through authlib-injector, as the game does), and hands everyone their skins.
    let mut jvm_args = if signs_in_through_wisp() {
        let skins = crate::skin_server(app).await.ok_or("Couldn't start Wisp's skin service, which players on this server sign in through.")?;
        let injector = launch::authlib_injector(&network.downloads, &paths.game_files(), concurrency, &report).await.map_err(|error| error.to_string())?;
        skins.jvm_args(&injector)
    } else {
        Vec::new()
    };
    if server.aikar_flags {
        jvm_args.push(format!("-Xms{memory_mb}M"));
        jvm_args.extend(core_hosting::AIKAR_FLAGS.iter().map(|flag| flag.to_string()));
    }
    // The player's own come last, so theirs win.
    jvm_args.extend(server.jvm_args.as_deref().map(core_hosting::split_args).unwrap_or_default());
    let options = PrepareOptions { memory_mb, java_major: server.java_major, java_paths: &java_paths, jvm_args, concurrency };
    let mut plan = install::prepare(&network.downloads, &paths.game_files(), &server, &dir, &options, &report).await.map_err(|error| error.to_string())?;
    // The player agreed to the EULA in Wisp (start refuses otherwise).
    core_hosting::accept_eula(&dir).map_err(|error| error.to_string())?;
    tidy_lists(app, id, &dir);
    let_owner_in(app, id, &dir).await;
    roles::before_start(app, id, &dir).await;
    voice::before_start(app, id);
    phones::before_start(app, id).await;

    // The server listens on a port of its own on this computer, and Wisp takes players at the
    // server's port and passes them on: so friends' Wisps come in the same way, mods and skins and
    // all, through whatever reaches the port (a playit tunnel, the router, the same network).
    let (keys, service) = {
        let hosting = app.state::<Hosting>();
        let live = lock(&hosting.live);
        let entry = live.get(id).ok_or("The server stopped.")?;
        (entry.keys.clone(), entry.service.clone())
    };
    let port = store.port_of(id).unwrap_or(core_hosting::DEFAULT_PORT);
    let bind = Properties::read(&dir)
        .get("server-ip")
        .and_then(|ip| ip.trim().parse::<IpAddr>().ok())
        .filter(|ip| !ip.is_unspecified())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    let inner_port = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|listener| listener.local_addr()).map(|address| address.port()).map_err(|error| format!("Couldn't find a free port for the server: {error}"))?;
    let inner = SocketAddr::new(bind, inner_port);
    *service.target.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(inner);
    *service.on_door.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(door_notes(app, id));
    chat::starting(app, &server, &dir, &service);
    let door = match Door::open(port, inner, &keys, service).await {
        Ok(door) => door,
        Err(error) => {
            netlog(app, Some(id), Level::Problem, "door", &format!("Couldn't take port {port} ({error}): another program (or another server) is using it."));
            return Err(PORT_TAKEN.to_string());
        }
    };
    netlog(app, Some(id), Level::Info, "server", &format!("Starting. Players join on port {port} (Wisp's door), which passes them to the server on 127.0.0.1:{inner_port}."));
    plan.listen_on(inner_port);
    if let Err(error) = wisp_core::hosting::rcon::prepare(&dir) {
        netlog(app, Some(id), Level::Info, "server", &format!("Spectate will be slower this time: {error}."));
    }

    let events = {
        let app = app.clone();
        let id = id.to_string();
        let seen = Arc::new(SyncMutex::new(Vec::<String>::new()));
        Arc::new(move |event: ServerEvent| match event {
            ServerEvent::Lines { lines } => {
                chat::console(&app, &id, &lines);
                phones::console(&app, &id, &lines);
                emit(&app, &id, Change::Lines { lines });
            }
            ServerEvent::Players { players } => {
                let joined: Vec<String> = {
                    let mut seen = lock(&seen);
                    let joined = players.iter().filter(|player| !seen.contains(player)).cloned().collect();
                    for player in seen.iter().filter(|player| !players.contains(player)) {
                        netlog(&app, Some(&id), Level::Info, "players", &format!("{player} left the game."));
                    }
                    seen.clone_from(&players);
                    joined
                };
                if !joined.is_empty() {
                    let (app, id) = (app.clone(), id.clone());
                    tauri::async_runtime::spawn(async move { players_changed(&app, &id, joined).await });
                }
                emit(&app, &id, Change::Players { players });
                social::announce_soon(&app);
            }
            ServerEvent::State { .. } => emit(&app, &id, Change::Changed),
        })
    };
    keep_message(app, id, &dir);
    let running = process::start(&plan, now_ms, events).map_err(|error| format!("Couldn't start Java: {error}"))?;
    {
        let hosting = app.state::<Hosting>();
        let mut live = lock(&hosting.live);
        let Some(entry) = live.get_mut(id) else {
            // Stopped while it was being set up.
            running.kill();
            chat::ended(app, id);
            return Ok(());
        };
        entry.process = Some(running.clone());
        entry.preparing = None;
        entry.door = Some(door);
    }
    for note in lock(&app.state::<Hosting>().notes).remove(id).unwrap_or_default() {
        running.note(&note);
    }
    let _ = store.update(id, |server| server.last_started = Some(now_ms()));
    let watcher = {
        let app = app.clone();
        let id = id.to_string();
        tauri::async_runtime::spawn(async move { watch(app, id, running).await })
    };
    if let Some(live) = lock(&app.state::<Hosting>().live).get_mut(id) {
        live.tasks.push(watcher);
    }
    if server.open_port {
        open_port(app, id).await;
        phones::open_ports(app, id).await;
    }
    // playit (builds that run its agent, once linked): the agent carries players from the
    // server's tunnel, and the tunnel is checked against the server, pointed at its port and made
    // if it has none, every time it starts. In the background: the server starts meanwhile.
    if crate::playit::keeps_addresses(app) {
        let (handle, server_id) = (app.clone(), id.to_string());
        let task = tauri::async_runtime::spawn(async move {
            keep_address_while_live(&handle, &server_id).await;
        });
        if let Some(live) = lock(&app.state::<Hosting>().live).get_mut(id) {
            live.tasks.push(task);
        }
    }
    emit(app, id, Change::Changed);
    Ok(())
}

/// Writes down what happens at a server's door: games coming and going (with how long they
/// stayed and whether the connection broke, which tells a tunnel's drop from a player leaving),
/// and a server that didn't answer behind it.
fn door_notes(app: &AppHandle, id: &str) -> tunnel::OnDoor {
    let (app, id) = (app.clone(), id.to_string());
    // The last "server down" note, so a game retrying every second doesn't fill the log.
    let quiet_until = Arc::new(SyncMutex::new(std::time::Instant::now()));
    Arc::new(move |note: tunnel::DoorNote| {
        let way = |from: &SocketAddr| match from.ip() {
            ip if ip.is_loopback() => if crate::playit::agent_running(&app) { "through playit".to_string() } else { "from this computer".to_string() },
            IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => format!("from {ip} on the same network"),
            ip => format!("from {ip} (the router's opening)"),
        };
        match note {
            tunnel::DoorNote::Game { from } => netlog(&app, Some(&id), Level::Info, "door", &format!("A game came in {}.", way(&from))),
            tunnel::DoorNote::GameEnded { from, after, broke } => {
                let stayed = if after.as_secs() >= 60 { format!("{} min {} s", after.as_secs() / 60, after.as_secs() % 60) } else { format!("{} s", after.as_secs()) };
                match broke {
                    None => netlog(&app, Some(&id), Level::Info, "door", &format!("A game's connection {} closed after {stayed}.", way(&from))),
                    Some(error) => netlog(
                        &app,
                        Some(&id),
                        Level::Warn,
                        "door",
                        &format!("A game's connection {} broke after {stayed} ({error}). If players dropped at that moment, the way in (the tunnel, the router, their internet) cut out, not the server.", way(&from)),
                    ),
                }
            }
            tunnel::DoorNote::ServerDown { from, error } => {
                let mut quiet = lock(&quiet_until);
                if std::time::Instant::now() >= *quiet {
                    *quiet = std::time::Instant::now() + Duration::from_secs(30);
                    netlog(&app, Some(&id), Level::Problem, "door", &format!("A game came in {}, but the server didn't answer behind the door ({error}). It may still be starting, or have stopped.", way(&from)));
                }
            }
            tunnel::DoorNote::Wisp { from, known } => {
                let who = if known { "A friend's Wisp" } else { "A Wisp joining by the address" };
                netlog(&app, Some(&id), Level::Info, "door", &format!("{who} knocked {}.", way(&from)));
            }
        }
    })
}

/// Asks the router to open the server's port, so anyone with the address can join.
async fn open_port(app: &AppHandle, id: &str) {
    let Some(port) = store(&app.state::<Paths>()).port_of(id) else {
        return;
    };
    let Some(lan) = tunnel::lan_address() else {
        return;
    };
    let mapping = tunnel::upnp::map(tunnel::upnp::Protocol::TCP, SocketAddr::new(lan.into(), port), "Wisp server").await;
    let Some(mapping) = mapping.map(Arc::new) else {
        netlog(app, Some(id), Level::Warn, "router", &format!("The router didn't open port {port} (it may not allow UPnP, or it's behind another router). Friends' Wisps still try a direct link, and a playit address works anyway."));
        emit(app, id, Change::Failed { message: "Your router didn't open the port (it may not allow UPnP). Friends can still join through Wisp.".into() });
        return;
    };
    netlog(app, Some(id), Level::Info, "router", &format!("The router opened port {port}: anyone can join at {}.", mapping.external()));
    let renewing = {
        let mapping = mapping.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(tunnel::upnp::LEASE / 2).await;
                mapping.renew().await;
            }
        })
    };
    let hosting = app.state::<Hosting>();
    let mut live = lock(&hosting.live);
    match live.get_mut(id) {
        Some(entry) => {
            entry.port_mapping = Some(mapping);
            entry.tasks.push(renewing);
        }
        None => {
            renewing.abort();
            let mapping = mapping.clone();
            tauri::async_runtime::spawn(async move { mapping.remove().await });
        }
    }
}

/// Follows a running server until it ends, then cleans up after it: the link, the router's
/// openings, and a restore point of its world.
async fn watch(app: AppHandle, id: String, running: Arc<ServerProcess>) {
    // Whoever has its code, or is a friend, sees it's on its way up (and joining waits for it).
    announce_code(&app, &id, CodeSays::Starting);
    social::announce_soon(&app);
    // Friends see it once it's up. The link and the mod list are made ready then too, so a
    // friend who asks to join is answered at once.
    {
        let mut waited = 0;
        while running.state() == RunState::Starting && waited < 900 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            waited += 1;
        }
        social::announce_soon(&app);
        if running.state() == RunState::Running {
            netlog(&app, Some(&id), Level::Info, "server", &format!("Up after {waited} s: players can join."));
            chat::up(&app, &id);
            let check = tauri::async_runtime::spawn(check_address_once_up(app.clone(), id.clone()));
            let watch = tauri::async_runtime::spawn(address::watch(app.clone(), id.clone()));
            if let Some(live) = lock(&app.state::<Hosting>().live).get_mut(&id) {
                live.tasks.extend([check, watch]);
            }
        }
        if running.state() == RunState::Running
            && let Some(server) = store(&app.state::<Paths>()).get(&id)
        {
            if let Some(hours) = server.restart_every_hours.filter(|hours| *hours > 0) {
                let task = tauri::async_runtime::spawn(restart_later(app.clone(), id.clone(), running.clone(), hours));
                if let Some(live) = lock(&app.state::<Hosting>().live).get_mut(&id) {
                    live.tasks.push(task);
                }
            }
            let _ = ready_for_joins(&app, &server).await;
            roles::ready(&app, &id).await;
            let announcing = tauri::async_runtime::spawn(keep_announcing(app.clone(), id.clone()));
            let listening = tauri::async_runtime::spawn(listen_for_code_joins(app.clone(), id.clone()));
            if let Some(live) = lock(&app.state::<Hosting>().live).get_mut(&id) {
                live.tasks.extend([announcing, listening]);
            }
            if server.friends_join || !server.invited.is_empty() {
                let _ = link_for(&app, &server).await;
            }
        }
    }
    let exit = running.wait().await;
    let ended = lock(&app.state::<Hosting>().live).remove(&id);
    chat::ended(&app, &id);
    if let Some(ended) = ended {
        if let Some(link) = &ended.link {
            link.close().await;
        }
        if let Some(mapping) = &ended.port_mapping {
            mapping.remove().await;
        }
        phones::ended(ended.phones).await;
        for task in ended.tasks {
            task.abort();
        }
    }
    let paths = app.state::<Paths>();
    let store = store(&paths);
    if let (Some(server), Some(dir)) = (store.get(&id), store.dir_of(&id))
        && server.backups
        && dir.join(world::WORLD).join("level.dat").is_file()
    {
        let snapshots = restore_points(&paths);
        let name = server.name.clone();
        let key = snapshot_key(&id);
        let world_dir = dir.join(world::WORLD);
        let _ = blocking(move || {
            snapshots
                .create(&world_dir, NewSnapshot { instance_id: &key, world: world::WORLD, name: &name, reason: SnapshotReason::Auto, label: Some("When the server stopped".into()), now: now_ms() })
                .map(|_| ())
                .map_err(|error| error.to_string())
        })
        .await;
    }
    // Crashed as it loaded: Wisp reads why, fixes what it can and starts it again (a few times in a
    // row at most), saying what it did. What it can't fix it explains.
    let mut explained = None;
    let place = wisp_core::doctor::mods_place(store.get(&id).is_some_and(|server| server.instance_id.is_some()));
    let quitting = app.state::<Hosting>().quitting.load(Ordering::SeqCst);
    if exit.crashed && exit.reason.is_none() && running.ready_at().is_none() && !quitting {
        match fix_after_crash(&app, &id, &running).await {
            AfterCrash::Fixed(notes) => {
                let attempts = {
                    let hosting = app.state::<Hosting>();
                    let mut fixes = lock(&hosting.fixes);
                    let count = fixes.entry(id.clone()).or_insert(0);
                    *count += 1;
                    *count
                };
                if attempts > REPAIRS {
                    explained = Some(format!("Wisp repaired it {REPAIRS} times in a row, and it still stops. 1) Open the Console and read its last lines. 2) If you added or updated a mod lately, open {place} and turn that one off. 3) Start the server again."));
                } else {
                    emit(&app, &id, Change::Fixed { message: notes.join(" ") });
                    lock(&app.state::<Hosting>().notes).insert(id.clone(), notes);
                    if begin(&app, &id).is_ok() {
                        return;
                    }
                }
            }
            AfterCrash::Explained(text) => explained = Some(text),
            AfterCrash::Unknown => {}
        }
    }
    let failure = match exit.reason {
        Some("eula") => Some("The server stopped at Minecraft's EULA. Agree to it for this server and start it again.".to_string()),
        Some("port") => Some(PORT_TAKEN.to_string()),
        _ if exit.crashed => Some(match explained {
            Some(text) => format!("{text} Its console shows more."),
            None => format!("The server stopped, and Wisp couldn't tell why. 1) Open the Console and look at its last lines: they often name a mod. 2) If you added or updated a mod lately, open {place} and turn that one off. 3) Start the server again."),
        }),
        _ => None,
    };
    if let Some(failure) = &failure {
        let name = store.get(&id).map_or_else(|| "A server".to_string(), |server| server.name);
        notify(&app, Notification::new(format!("stopped:{id}:{}", now_ms()), Category::Servers, format!("{name} stopped"), now_ms()).body(failure.clone()).target(Target::HostedServer { server_id: id.clone() }));
    }
    match &failure {
        Some(failure) => netlog(&app, Some(&id), Level::Problem, "server", &format!("Stopped: {failure}")),
        None => netlog(&app, Some(&id), Level::Info, "server", "Stopped."),
    }
    lock(&app.state::<Hosting>().last_exit).insert(id.clone(), (exit, failure));
    announce_code(&app, &id, CodeSays::Stopped);
    if lock(&app.state::<Hosting>().live).is_empty() {
        crate::playit::servers_stopped(&app).await;
    }
    emit(&app, &id, Change::Changed);
    social::announce_soon(&app);
}

/// playit's agent connected, dropped or changed: running servers' pages show it.
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub fn playit_changed(app: &AppHandle) {
    let live: Vec<String> = lock(&app.state::<Hosting>().live).keys().cloned().collect();
    for id in live {
        emit(app, &id, Change::Changed);
    }
}

/// Gives the server a playit address of its own (builds that run playit's agent): a tunnel to its
/// port, made on the player's linked playit account.
#[tauri::command]
pub async fn set_up_server_address(id: String, app: AppHandle) -> Result<HostedView, String> {
    let store = store(&app.state::<Paths>());
    // Asked for: Wisp keeps one again, even if it was taken away before.
    store.update(&id, |server| server.playit_off = false).map_err(|error| error.to_string())?;
    if !crate::playit::keeps_addresses(&app) {
        return Err("Link Wisp to playit.gg first.".into());
    }
    if is_live(&app, &id) {
        if let Err(problem) = crate::playit::server_starting(&app).await {
            let problem = format!("playit's agent couldn't start: {problem}");
            address_trouble(&app, &id, Some(&problem.clone().into()));
            return Err(problem);
        }
    }
    let kept = keep_address_from(&app, &id, Room::Wait).await;
    if let Err(problem) = &kept {
        // Asked for by hand, so Wisp stays on it for a while, whether or not the server runs:
        // the player may be making room, or playit may be back in a moment.
        let (app, id, problem) = (app.clone(), id.clone(), problem.clone());
        tauri::async_runtime::spawn(async move { keep_address_trying(&app, &id, Instant::now() + ROOM_MADE_WITHIN, Some(problem)).await });
    }
    let server = kept.map_err(|problem| problem.message)?.ok_or("This server uses an address of your own.")?;
    Ok(view(&app, server))
}

/// One at a time per server: keeping its address while another keep is going waits for it.
fn keeping_gate(id: &str) -> Arc<tokio::sync::Mutex<()>> {
    static GATES: std::sync::OnceLock<SyncMutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = std::sync::OnceLock::new();
    lock(GATES.get_or_init(Default::default)).entry(id.to_string()).or_default().clone()
}

/// Whether an address is one of playit's (`name.gl.joinmc.link`, `name.ply.gg:12345`).
fn is_playit_address(address: &str) -> bool {
    let host = address.rsplit_once(':').map_or(address, |(host, _)| host).trim_end_matches('.').to_ascii_lowercase();
    host.ends_with(".joinmc.link") || host.ends_with(".ply.gg") || host.ends_with(".playit.gg") || host.ends_with(".playit.plus")
}

fn same_address(one: &str, other: &str) -> bool {
    let plain = |address: &str| address.trim().trim_end_matches('.').to_ascii_lowercase();
    plain(one) == plain(other)
}

/// Keeps a server's playit address right, in builds that run playit's agent once linked: its
/// tunnel pointed at the server's port, made when it has none, and the address what playit says
/// it is. Done whenever the server starts, after linking, and whenever playit says its tunnels
/// changed. None when Wisp doesn't keep this server's address (it's the player's own, or they
/// took it away).
pub async fn keep_address(app: &AppHandle, id: &str) -> Result<Option<HostedServer>, String> {
    keep_address_from(app, id, Room::Wait).await.map_err(|problem| problem.message)
}

/// What a server without an address does when the playit account has no room for another.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Room {
    /// Takes a stopped server's, or waits for room.
    Wait,
    /// Goes without: it doesn't need one now, and leaves the room to those that do.
    Yield,
}

/// How long Wisp goes on asking after the player goes to make room on playit.gg.
const ROOM_MADE_WITHIN: Duration = Duration::from_secs(15 * 60);

async fn keep_address_from(app: &AppHandle, id: &str, room: Room) -> Result<Option<HostedServer>, AddressProblem> {
    if !crate::playit::keeps_addresses(app) {
        return Ok(None);
    }
    let gate = keeping_gate(id);
    let _held = gate.lock().await;
    let _asking = Asking::start(app, id);
    let store = store(&app.state::<Paths>());
    let server = store.get(id).ok_or_else(|| GONE.to_string())?;
    if server.playit_off {
        return Ok(None);
    }
    // An address with no tunnel on record that isn't playit's is the player's own: left as it
    // is. A playit one finds its tunnel by the address (or, from an earlier link, is made again).
    if server.tunnel.is_none() && server.address.as_deref().is_some_and(|address| !is_playit_address(address)) {
        return Ok(None);
    }
    let port = store.port_of(id).unwrap_or(core_hosting::DEFAULT_PORT);
    let others: Vec<HostedServer> = store.list().into_iter().filter(|other| other.id != id).collect();
    // Stopped servers' tunnels, the one unused longest first: given to this server only when the
    // playit account has no room for another.
    let mut stopped: Vec<&HostedServer> = others.iter().filter(|other| other.tunnel.is_some() && !is_live(app, &other.id)).collect();
    stopped.sort_by_key(|other| other.last_started.unwrap_or(other.created));
    let taken = crate::playit::Taken {
        tunnels: others.iter().filter_map(|other| other.tunnel.clone()).collect(),
        ports: others.iter().filter_map(|other| store.port_of(&other.id)).collect(),
        givable: if room == Room::Wait { stopped.iter().filter_map(|other| other.tunnel.clone()).collect() } else { Vec::new() },
        waits: room == Room::Wait,
    };
    let kept = match crate::playit::keep_tunnel(app, server.tunnel.as_deref(), server.address.as_deref(), &server.name, port, taken).await {
        Ok(kept) => kept,
        Err(error) => {
            // An address that reaches nothing any more isn't one to give anybody.
            if error.old_gone && server.address.is_some() {
                let _ = store.update(id, |server| {
                    server.lost_address = server.address.take();
                    server.tunnel = None;
                });
            }
            // A stopped server goes without for now, which isn't a problem to show anyone.
            if room == Room::Wait || !error.full {
                address_trouble(app, id, Some(&error));
            }
            return Err(error);
        }
    };
    address_trouble(app, id, None);
    let old = server.address.clone().or_else(|| server.lost_address.clone());
    // The account was full: the stopped server that had this tunnel gives its address up.
    if let Some(from) = kept.taken_from.as_deref().and_then(|tunnel| others.iter().find(|other| other.tunnel.as_deref() == Some(tunnel))) {
        let _ = store.update(&from.id, |other| {
            other.address = None;
            other.tunnel = None;
            other.address_went_to = Some(server.name.clone());
        });
        let said = format!("The playit account had no room for another address, so {} (stopped since it last ran) gave its address to {}. It gets one again when it starts.", from.name, server.name);
        netlog(app, Some(&from.id), Level::Warn, "playit", &said);
        netlog(app, Some(id), Level::Info, "playit", &said);
        notify(
            app,
            Notification::new(format!("address-moved:{}:{}", from.id, now_ms()), Category::Servers, format!("{} has {}'s address now", server.name, from.name), now_ms())
                .body(format!("Your playit account has room for so many addresses, and {} wasn't running. It gets an address again when it starts.", from.name))
                .target(Target::HostedServer { server_id: id.to_string() }),
        );
        emit(app, &from.id, Change::Changed);
    }
    let updated = store
        .update(id, |server| {
            server.address = Some(kept.address.clone());
            server.tunnel = Some(kept.id.clone());
            server.address_went_to = None;
            server.lost_address = None;
        })
        .map_err(|error| error.to_string())?;
    if let Some(from) = kept.moved_from {
        netlog(
            app,
            Some(id),
            Level::Warn,
            "playit",
            &format!("playit's tunnel sent players to port {from}, but the server is on port {port}. Wisp pointed it at {port}: players coming in through {} reach the server now.", kept.address),
        );
    }
    match &old {
        Some(old) if !same_address(old, &kept.address) => {
            let why = if kept.made { "Wisp made it a new one" } else { "playit changed it" };
            netlog(app, Some(id), Level::Warn, "playit", &format!("The server's address is now {} ({why}); {old} no longer reaches it. Friends with Wisp and the server code find the new one by themselves.", kept.address));
            notify(
                app,
                Notification::new(format!("address:{id}:{}", now_ms()), Category::Servers, format!("{} has a new address", server.name), now_ms())
                    .body(format!("{} (the old one, {old}, stopped working). Send it to anyone who joins by the address; friends with Wisp and the server code find it by themselves.", kept.address))
                    .target(Target::HostedServer { server_id: id.to_string() }),
            );
        }
        None => netlog(app, Some(id), Level::Info, "playit", &format!("The server's public address is {} (a playit tunnel to port {port} here).", kept.address)),
        Some(_) if kept.moved_from.is_none() => netlog(app, Some(id), Level::Info, "playit", &format!("{} checked: playit's tunnel points at port {port} here, the server's.", kept.address)),
        Some(_) => {}
    }
    if is_live(app, id) {
        announce_code(app, id, code_says_now(app, id));
        // Up already when its address came: nobody has checked that one yet.
        let up = lock(&app.state::<Hosting>().live).get(id).and_then(|live| live.process.clone()).is_some_and(|process| process.state() == RunState::Running);
        if up && old.as_deref().is_none_or(|old| !same_address(old, &kept.address)) {
            check_address_soon(app, id);
        }
    }
    emit(app, id, Change::Changed);
    Ok(Some(updated))
}

/// Marks a server's address as being asked for, for as long as it's held (however it ends).
struct Asking {
    app: AppHandle,
    id: String,
}

impl Asking {
    fn start(app: &AppHandle, id: &str) -> Asking {
        *lock(&app.state::<Hosting>().address_asks).entry(id.to_string()).or_default() += 1;
        emit(app, id, Change::Changed);
        Asking { app: app.clone(), id: id.to_string() }
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        {
            let hosting = self.app.state::<Hosting>();
            let mut asks = lock(&hosting.address_asks);
            if let Some(count) = asks.get_mut(&self.id) {
                *count -= 1;
                if *count == 0 {
                    asks.remove(&self.id);
                }
            }
        }
        emit(&self.app, &self.id, Change::Changed);
    }
}

/// Keeps why a server's address isn't right (none once it is), for its page. The connection log
/// gets each reason once, not every try.
fn address_trouble(app: &AppHandle, id: &str, problem: Option<&AddressProblem>) {
    let before = {
        let hosting = app.state::<Hosting>();
        let mut problems = lock(&hosting.address_problems);
        match problem {
            Some(problem) => problems.insert(id.to_string(), problem.clone()),
            None => problems.remove(id),
        }
    };
    if let Some(problem) = problem.filter(|problem| before.as_ref() != Some(*problem)) {
        netlog(app, Some(id), Level::Problem, "playit", &format!("Couldn't get the server's playit address right: {}", problem.message));
    }
}

/// How long to wait before asking playit again, after so many tries that didn't work. A full
/// account is looked at often: the player may be making room right now. A lost link is the
/// player's to make again, so it's only looked at now and then (playit.gg may have been wrong).
fn address_retry_in(tries: usize, problem: &AddressProblem) -> Duration {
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

/// Gets a running server its address, trying again for as long as it runs: playit may be down
/// for a moment, or the player may be making room on their account. A newer run of tries (the
/// server started again, playit was linked again) takes over from this one.
async fn keep_address_while_live(app: &AppHandle, id: &str) {
    keep_address_trying(app, id, Instant::now(), None).await;
}

/// `keep_address_while_live`, and until `until` when the server isn't running. `failed`: it was
/// just tried, and didn't work.
async fn keep_address_trying(app: &AppHandle, id: &str, until: Instant, mut failed: Option<AddressProblem>) {
    let run = {
        let hosting = app.state::<Hosting>();
        let mut tries = lock(&hosting.address_tries);
        let run = tries.entry(id.to_string()).or_default();
        *run += 1;
        *run
    };
    let current = || lock(&app.state::<Hosting>().address_tries).get(id) == Some(&run);
    let mut tries = 0;
    let mut told = false;
    while current() && (is_live(app, id) || Instant::now() < until) && crate::playit::keeps_addresses(app) {
        if let Some(problem) = failed.take() {
            tries += 1;
            // Not before the second try: what the first one ran into is often over by then.
            if tries >= if problem.full || problem.unlinked { 1 } else { 3 } && is_live(app, id) && !std::mem::replace(&mut told, true) {
                // Not `Failed`: the server itself is fine, and people on this network can join.
                let name = store(&app.state::<Paths>()).get(id).map_or_else(|| "The server".into(), |server| server.name);
                notify(
                    app,
                    Notification::new(format!("no-address:{id}:{}", now_ms()), Category::Servers, format!("{name} is up, but has no public address yet"), now_ms())
                        .body(problem.message.clone())
                        .target(Target::HostedServer { server_id: id.to_string() }),
                );
            }
            address::wait_to_retry(app, id, address_retry_in(tries, &problem), !problem.unlinked).await;
            if !current() {
                return;
            }
            address::set_next(app, id, None);
            continue;
        }
        let agent = if is_live(app, id) { crate::playit::server_starting(app).await } else { Ok(()) };
        failed = match agent {
            Err(problem) => {
                // The agent couldn't start: asking for the address says why, as plainly.
                let said = keep_address_from(app, id, Room::Wait).await.err();
                let problem = said.unwrap_or_else(|| AddressProblem::from(format!("playit's agent couldn't start: {problem}")));
                address_trouble(app, id, Some(&problem));
                Some(problem)
            }
            Ok(()) => keep_address_from(app, id, Room::Wait).await.err(),
        };
        if failed.is_none() {
            return;
        }
    }
}

/// Keeps a server's address right in the background (from playit's notes, a port change).
fn keep_address_soon(app: &AppHandle, id: &str) {
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        let _ = keep_address(&app, &id).await;
    });
}

/// This computer was just linked to playit: every server gets its address, one after another.
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub fn playit_linked(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Running ones first (with the agent, stopped with the key before this one), so they
        // have the room the account has. The rest never take each other's.
        let (live, stopped): (Vec<_>, Vec<_>) = store(&app.state::<Paths>()).list().into_iter().partition(|server| is_live(&app, &server.id));
        for server in live {
            let (app, id) = (app.clone(), server.id);
            let first = tauri::async_runtime::spawn(async move { keep_address_while_live(&app, &id).await });
            // One that keeps failing goes on trying by itself, and doesn't hold up the others.
            let _ = tokio::time::timeout(Duration::from_secs(120), first).await;
        }
        // One that never had an address gets it when it starts: the account's room isn't spent
        // on servers nobody plays.
        for server in stopped.into_iter().filter(|server| server.tunnel.is_some() || server.address.is_some() || server.lost_address.is_some()) {
            // No room for this one, so none for the rest either.
            if keep_address_from(&app, &server.id, Room::Yield).await.is_err_and(|problem| problem.full) {
                break;
            }
        }
    });
}

/// What playit says this computer's tunnels are, held against every server's: an address playit
/// changed is taken up, a tunnel pointing at the wrong port is pointed back, and a running
/// server whose tunnel is gone gets its address made again.
#[cfg_attr(not(feature = "playit"), allow(dead_code))]
pub fn playit_tunnels(app: &AppHandle, known: &[crate::playit::KnownTunnel]) {
    let store = store(&app.state::<Paths>());
    for server in store.list() {
        if server.playit_off {
            continue;
        }
        let port = store.port_of(&server.id).unwrap_or(core_hosting::DEFAULT_PORT);
        let live = is_live(app, &server.id);
        match server.tunnel.as_deref().map(|id| known.iter().find(|tunnel| tunnel.id == id)) {
            Some(Some(tunnel)) => {
                let wrong_port = tunnel.local_port != port || !tunnel.here;
                let new_address = !tunnel.address.is_empty() && server.address.as_deref().is_none_or(|address| !same_address(address, &tunnel.address));
                // A running server's port is the one its door listens on; a stopped one's is
                // set right when it starts.
                if (wrong_port && live) || new_address {
                    keep_address_soon(app, &server.id);
                }
            }
            Some(None) if live => keep_address_soon(app, &server.id),
            // An address from before Wisp kept track of tunnels: matched up while it runs.
            None if live && server.address.as_deref().is_some_and(is_playit_address) => keep_address_soon(app, &server.id),
            _ => {}
        }
    }
}

/// `check_address_once_up`, in the background.
fn check_address_soon(app: &AppHandle, id: &str) {
    tauri::async_runtime::spawn(check_address_once_up(app.clone(), id.to_string()));
}

/// Once a server is up, asks its address the way a game would, from the internet, and says
/// in the connection log (and a notification, when it doesn't answer) whether players can get
/// in. Through playit, after its agent has connected.
async fn check_address_once_up(app: AppHandle, id: String) {
    let Some(server) = store(&app.state::<Paths>()).get(&id) else {
        return;
    };
    let Some(address) = server.address.clone() else {
        return;
    };
    if server.tunnel.is_some() {
        for _ in 0..30 {
            if crate::playit::agent_connected(&app) {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    // playit's edge learns of the agent a moment after it connects.
    tokio::time::sleep(Duration::from_secs(3)).await;
    for attempt in 0..3 {
        if !is_live(&app, &id) {
            return;
        }
        let address = store(&app.state::<Paths>()).get(&id).and_then(|server| server.address).unwrap_or_else(|| address.clone());
        if wisp_core::servers::status(&address).await.online {
            netlog(&app, Some(&id), Level::Info, "check", &format!("Checked {address} from the internet, the way a game sees it: it answers. Players can join by it."));
            return;
        }
        if attempt < 2 {
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
    }
    // Something Wisp can fix by itself, most times.
    if address::mend(&app, &id).await || !is_live(&app, &id) {
        return;
    }
    // Another address since, or none by choice: what this one did no longer matters.
    if store(&app.state::<Paths>()).get(&id).and_then(|server| server.address).is_none_or(|now| !same_address(&now, &address)) {
        return;
    }
    let port = store(&app.state::<Paths>()).port_of(&id).unwrap_or(core_hosting::DEFAULT_PORT);
    let hint = if server.tunnel.is_some() {
        "Wisp checked its tunnel and connected to playit.gg afresh, which didn't help: playit's network may have a problem of its own. \"New address\" on the server's page gives it another.".to_string()
    } else {
        format!("If it's a playit address from playit's own app, check its tunnel points at 127.0.0.1, port {port}.")
    };
    netlog(&app, Some(&id), Level::Problem, "check", &format!("Checked {address} from the internet: nothing answered, three times in half a minute. Players can't join by it right now. {hint}"));
    notify(
        &app,
        Notification::new(format!("unreachable:{id}:{}", now_ms()), Category::Servers, format!("{}'s address isn't answering", server.name), now_ms())
            .body(format!("Nothing answers at {address}, so players can't join by it right now. Friends with Wisp may still get in another way. {hint}"))
            .target(Target::HostedServer { server_id: id.clone() }),
    );
}

/// Whether the server's address reaches it from the internet, asked the way a game would.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddressCheck {
    reachable: bool,
    /// When it isn't, why that may be.
    hint: Option<String>,
}

#[tauri::command]
pub async fn check_server_address(id: String, app: AppHandle) -> Result<AddressCheck, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let address = server.address.clone().ok_or("Give the server an address first.")?;
    if !process_of(&app, &id).is_some_and(|process| process.state() == RunState::Running) {
        return Ok(AddressCheck { reachable: false, hint: Some("Start the server, then check again: the address only answers while it runs.".into()) });
    }
    let started = std::time::Instant::now();
    let status = wisp_core::servers::status(&address).await;
    if status.online {
        netlog(&app, Some(&id), Level::Info, "check", &format!("Checked {address}: it answered like a game would see it, in {} ms.", started.elapsed().as_millis()));
    } else {
        let after = match started.elapsed().as_secs() {
            0 => "nothing is there to answer".to_string(),
            seconds => format!("nothing answered within {seconds} s"),
        };
        netlog(&app, Some(&id), Level::Problem, "check", &format!("Checked {address}: {after}."));
        // Fixed by itself where that's possible; the page follows.
        static MENDING: AtomicBool = AtomicBool::new(false);
        if server.tunnel.is_some() && !MENDING.swap(true, Ordering::SeqCst) {
            let (app, id) = (app.clone(), id.clone());
            tauri::async_runtime::spawn(async move {
                address::mend(&app, &id).await;
                MENDING.store(false, Ordering::SeqCst);
            });
        }
    }
    Ok(if status.online {
        AddressCheck { reachable: true, hint: None }
    } else {
        let cut_off = match server.tunnel.is_some() || is_playit_address(&address) {
            true => crate::playit::problem(&app).await,
            false => None,
        };
        AddressCheck {
            reachable: false,
            hint: Some(cut_off.unwrap_or_else(|| {
                if server.tunnel.is_some() && crate::playit::keeps_addresses(&app) {
                    return format!("Nothing answered at {address}. Wisp is checking its tunnel and connecting to playit.gg afresh; the Connections tab says when it answers again.");
                }
                format!(
                    "Nothing answered at {address}. If it's a playit address, check playit is running and its tunnel points at 127.0.0.1, port {}.",
                    store.port_of(&id).unwrap_or(core_hosting::DEFAULT_PORT)
                )
            })),
        }
    })
}

/// Restarts a server after so many hours, warning the players on it first.
async fn restart_later(app: AppHandle, id: String, running: Arc<ServerProcess>, hours: u32) {
    let warnings = [(Duration::from_secs(5 * 60), "in 5 minutes"), (Duration::from_secs(60), "in a minute"), (Duration::from_secs(10), "in 10 seconds")];
    let mut left = Duration::from_secs(u64::from(hours) * 3600);
    for (before, when) in warnings {
        let wait = left.saturating_sub(before);
        tokio::time::sleep(wait).await;
        left -= wait;
        if !running.players().is_empty() {
            let _ = running.send(&format!("say The server restarts {when} (it does every {hours} h). Back in a moment.")).await;
        }
    }
    tokio::time::sleep(left).await;
    running.note("Restarting, as scheduled.");
    // On a task of its own: stopping ends the tasks that belong to this run, this one included.
    tauri::async_runtime::spawn(async move {
        let _ = restart_hosted_server(id, app).await;
    });
}

/// Starts the servers set to start whenever Wisp opens.
pub fn start_with_wisp(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // After the window is up, so opening Wisp stays quick.
        tokio::time::sleep(Duration::from_secs(3)).await;
        let servers = store(&app.state::<Paths>()).list();
        for server in servers.into_iter().filter(|server| server.start_with_wisp && server.eula) {
            let _ = begin(&app, &server.id);
        }
    });
}

enum AfterCrash {
    /// Fixed: what Wisp did, one sentence each.
    Fixed(Vec<String>),
    /// What's wrong, when Wisp couldn't fix it.
    Explained(String),
    Unknown,
}

/// Whether a mod can leave a server without harm. Out of a world that has its blocks, they'd be gone
/// for good, so there it has to be certain that the mod does nothing on a server.
async fn harmless_to_set_aside(app: &AppHandle, dir: &std::path::Path, file: &str) -> bool {
    if !dir.join(world::WORLD).join("level.dat").is_file() {
        return true;
    }
    let jar = dir.join("mods").join(file);
    let Ok((draws, sha1)) = blocking(move || Ok((wisp_core::doctor::only_draws(&jar), pack::hash_file(&jar).map(|(sha1, _)| sha1)))).await else {
        return false;
    };
    let Some(sha1) = sha1.filter(|_| !draws) else {
        return draws;
    };
    let network = app.state::<Network>();
    let Ok(found) = wisp_core::modrinth::versions_by_hashes(&network.client, &[sha1]).await else {
        return false;
    };
    let ids: Vec<String> = found.into_values().map(|version| version.project_id).collect();
    wisp_core::modrinth::projects(&network.client, &ids).await.is_ok_and(|projects| projects.iter().any(|project| project.server_side == "unsupported"))
}

/// Repairs in a row before Wisp leaves it to its owner. Each one changes something.
const REPAIRS: u32 = 6;

/// Reads why a server crashed as it loaded, and fixes what it can: a mod that only runs in the game
/// is set aside; a mod the server needs comes in from its instance (left out by a wrong label),
/// else from Modrinth; too little memory gets more.
async fn fix_after_crash(app: &AppHandle, id: &str, running: &ServerProcess) -> AfterCrash {
    use wisp_core::doctor::{self, Problem};
    let paths = app.state::<Paths>();
    let store = store(&paths);
    let (Some(server), Some(dir)) = (store.get(id), store.dir_of(id)) else {
        return AfterCrash::Unknown;
    };
    let console: Vec<String> = running.console().into_iter().map(|line| line.text).collect();
    let (since, loader, read_dir) = (running.started_at(), server.loader, dir.clone());
    let Ok(problems) = blocking(move || Ok(doctor::diagnose_server(&read_dir, loader, &console, since))).await else {
        return AfterCrash::Unknown;
    };
    if problems.is_empty() {
        return AfterCrash::Unknown;
    }
    let mut notes = Vec::new();
    for problem in &problems {
        match problem {
            Problem::ClientOnly { file, name } => {
                if harmless_to_set_aside(app, &dir, file).await && mods::set_aside(&dir, file, name, now_ms()).is_ok() {
                    notes.push(format!("{name} only runs in the game, so Wisp set it aside on this server (players still get it)."));
                }
            }
            // Bringing in what only runs in the game would crash it again.
            Problem::Missing { id: wanted, .. } if doctor::draws_only_id(wanted) => {}
            Problem::Missing { id: wanted, .. } => {
                // From the instance first (a wrong label left it out), so players and server
                // have the same build.
                let instance_dir = server.instance_id.as_deref().and_then(|instance| paths.instances().dir_of(instance));
                if let Some(instance_dir) = instance_dir {
                    let wanted = wanted.clone();
                    let found = blocking(move || {
                        let mods = doctor::scan(&instance_dir);
                        Ok(mods.into_iter().find(|info| info.answers_to(&wanted)).and_then(|info| pack::hash_file(&instance_dir.join(GAME_DIR).join("mods").join(&info.file)).map(|(sha1, _)| (sha1, info))))
                    })
                    .await
                    .ok()
                    .flatten();
                    // Not one that was set aside for crashing it: that would go round in circles.
                    if found.as_ref().is_some_and(|(sha1, _)| mods::set_aside_hashes(&dir).contains(sha1)) {
                        continue;
                    }
                    if let Some((sha1, info)) = found
                        && mods::mark_needed(&dir, &sha1).is_ok()
                    {
                        let name = if info.name.is_empty() { info.file.clone() } else { info.name.clone() };
                        notes.push(format!("The server needs {name}, so Wisp added it from the instance."));
                        continue;
                    }
                }
                // Else from Modrinth, into the server's own mods: the project whose jar really
                // answers to the id, with what it needs in turn.
                if server.software.is_some() || server.loader == wisp_core::instances::Loader::Vanilla {
                    continue;
                }
                let network = app.state::<Network>();
                let Ok(Some(project)) = doctor::project_providing(&network.client, server.loader, &server.game_version, wanted).await else {
                    continue;
                };
                if let Ok(added) = content::install(&network.downloads, &server, &dir, &project).await
                    && !added.is_empty()
                {
                    netlog(app, Some(id), Level::Info, "mods", &format!("Added {} from Modrinth: the server needed {wanted}.", added.join(", ")));
                    notes.push(format!("The server needs {}, so Wisp added it from Modrinth.", added.join(", ")));
                }
            }
            Problem::OutOfMemory => {
                let current = server.memory_mb.unwrap_or_else(|| core_hosting::automatic_memory_mb(core_hosting::mod_count(&dir), wisp_core::device::total_memory_mb()));
                let ceiling = wisp_core::device::total_memory_mb().map_or(8192, |total| (total * 6 / 10) as u32) / 512 * 512;
                let target = (current + 2048).min(ceiling) / 512 * 512;
                if target > current && store.update(id, |stored| stored.memory_mb = Some(target)).is_ok() {
                    notes.push(format!("The server ran out of memory, so Wisp gave it {:.1} GB.", f64::from(target) / 1024.0));
                }
            }
            _ => {}
        }
    }
    if !notes.is_empty() {
        notes.push("Starting it again.".into());
        return AfterCrash::Fixed(notes);
    }
    // One thing at a time: the first is what stopped it, and the rest often follows from it.
    let first = problems.first().map(|problem| format!("{} {}", problem.describe(loader), problem.server_steps(server.instance_id.is_some()))).unwrap_or_default();
    AfterCrash::Explained(first)
}

pub(crate) fn process_of(app: &AppHandle, id: &str) -> Option<Arc<ServerProcess>> {
    lock(&app.state::<Hosting>().live).get(id).and_then(|live| live.process.clone())
}

#[tauri::command]
pub async fn stop_hosted_server(id: String, app: AppHandle) -> Result<HostedView, String> {
    match process_of(&app, &id) {
        Some(process) => {
            process.stop().await;
        }
        None => {
            // Still being set up: stop that.
            let preparing = lock(&app.state::<Hosting>().live).remove(&id);
            if let Some(preparing) = preparing {
                for task in preparing.tasks {
                    task.abort();
                }
                chat::ended(&app, &id);
            }
        }
    }
    // The watcher tidies up; give it a moment so the answer shows the server stopped.
    for _ in 0..40 {
        if !is_live(&app, &id) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    emit(&app, &id, Change::Changed);
    let server = store(&app.state::<Paths>()).get(&id).ok_or(GONE)?;
    Ok(view(&app, server))
}

#[tauri::command]
pub async fn restart_hosted_server(id: String, app: AppHandle) -> Result<HostedView, String> {
    stop_hosted_server(id.clone(), app.clone()).await?;
    for _ in 0..100 {
        if !is_live(&app, &id) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    start_hosted_server(id, app).await
}

#[tauri::command]
pub async fn agree_server_eula(id: String, app: AppHandle) -> Result<HostedView, String> {
    let server = store(&app.state::<Paths>()).update(&id, |server| server.eula = true).map_err(|error| error.to_string())?;
    Ok(view(&app, server))
}

#[tauri::command]
pub async fn send_server_command(id: String, command: String, app: AppHandle) -> Result<(), String> {
    let process = process_of(&app, &id).ok_or("The server isn't running.")?;
    process.send(&command).await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_server_console(id: String, app: AppHandle) -> Result<Vec<ConsoleLine>, String> {
    Ok(process_of(&app, &id).map(|process| process.console()).unwrap_or_default())
}

/// Whether any server is running or starting (Wisp keeps going in the tray while one is).
pub fn any_running(app: &AppHandle) -> bool {
    app.try_state::<Hosting>().is_some_and(|hosting| !lock(&hosting.live).is_empty())
}

/// Stops every server carefully (on the way out of Wisp).
pub async fn stop_all(app: &AppHandle) {
    let running: Vec<(String, Option<Arc<ServerProcess>>)> = lock(&app.state::<Hosting>().live).iter().map(|(id, live)| (id.clone(), live.process.clone())).collect();
    let stops = running.into_iter().map(|(id, process)| {
        let app = app.clone();
        async move {
            match process {
                Some(process) => {
                    process.stop().await;
                }
                None => {
                    lock(&app.state::<Hosting>().live).remove(&id);
                    chat::ended(&app, &id);
                }
            }
        }
    });
    futures_join_all(stops).await;
    // Let the watchers take their restore points.
    for _ in 0..100 {
        if !any_running(app) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn futures_join_all<F: std::future::Future<Output = ()> + Send + 'static>(futures: impl Iterator<Item = F>) {
    let handles: Vec<_> = futures.map(tauri::async_runtime::spawn).collect();
    for handle in handles {
        let _ = handle.await;
    }
}

/// Quitting Wisp: stops the servers first (once), then exits. True when the exit should wait.
pub fn hold_exit_for_servers(app: &AppHandle) -> bool {
    let hosting = app.state::<Hosting>();
    if !any_running(app) || hosting.quitting.swap(true, Ordering::SeqCst) {
        return false;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        stop_all(&app).await;
        app.exit(0);
    });
    true
}

// ── Settings, players, world, backups ──

#[tauri::command]
pub async fn get_server_properties(id: String, app: AppHandle) -> Result<Vec<(String, String)>, String> {
    let dir = store(&app.state::<Paths>()).dir_of(&id).ok_or(GONE)?;
    Ok(Properties::read(&dir).pairs())
}

/// Changes server.properties. A running server reads it when it starts, so changes wait for a
/// restart (the screen says so).
#[tauri::command]
pub async fn set_server_properties(id: String, values: Vec<(String, String)>, app: AppHandle) -> Result<Vec<(String, String)>, String> {
    let dir = store(&app.state::<Paths>()).dir_of(&id).ok_or(GONE)?;
    let mut properties = Properties::read(&dir);
    for (key, value) in values {
        if !core_hosting::is_property_key(&key) {
            return Err(format!("\"{key}\" isn't a server setting."));
        }
        if key == "server-port" {
            let port: u16 = value.trim().parse().map_err(|_| "The port is a number from 1024 to 65535.")?;
            if port < 1024 {
                return Err("The port is a number from 1024 to 65535.".into());
            }
        }
        properties.set(&key, value.trim_end_matches(['\r', '\n']));
    }
    properties.write(&dir).map_err(|error| error.to_string())?;
    if !is_live(&app, &id) {
        // A new port: the playit tunnel follows it (a running server's when it starts again).
        keep_address_soon(&app, &id);
    }
    emit(&app, &id, Change::Changed);
    social::announce_soon(&app);
    Ok(properties.pairs())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayersView {
    whitelist: Vec<players::Entry>,
    ops: Vec<players::Entry>,
    banned: Vec<players::Entry>,
    online: Vec<String>,
    /// Phone players who go on a list once the server knows who they are.
    waiting: Vec<core_hosting::phones::Waiting>,
}

impl PlayersView {
    /// Whether a phone player goes on a list only once the server has seen them.
    fn expects(&self, list: List, name: &str) -> bool {
        let name = core_hosting::gamertags::clean(name).map(|tag| core_hosting::gamertags::player_name(&tag));
        name.is_some_and(|name| self.waiting.iter().any(|waiting| waiting.list == list && waiting.name.eq_ignore_ascii_case(&name)))
    }
}

#[tauri::command]
pub async fn get_server_players(id: String, app: AppHandle) -> Result<PlayersView, String> {
    let dir = store(&app.state::<Paths>()).dir_of(&id).ok_or(GONE)?;
    Ok(PlayersView {
        whitelist: players::read(&dir, List::Whitelist),
        ops: players::read(&dir, List::Ops),
        banned: players::read(&dir, List::Banned),
        online: process_of(&app, &id).map(|process| process.players()).unwrap_or_default(),
        waiting: phones::waiting(&app, &id),
    })
}

/// Puts someone on (or takes them off) the whitelist, operators or bans: through the console
/// while the server runs, in its files while it's stopped.
#[tauri::command]
pub async fn set_server_player(id: String, list: List, name: String, add: bool, app: AppHandle) -> Result<PlayersView, String> {
    let name = name.trim().to_string();
    if !players::valid_name(&name) {
        return Err(if name.starts_with('.') { "Gamertags are letters, numbers and spaces." } else { "Minecraft names are 3 to 16 letters, numbers or underscores." }.into());
    }
    let paths = app.state::<Paths>();
    let dir = store(&paths).dir_of(&id).ok_or(GONE)?;
    // Players on phones have a dot before their name, and are found another way.
    if name.starts_with('.') {
        phones::set_player(&app, &id, list, &name, add).await?;
        emit(&app, &id, Change::Changed);
        return get_server_players(id, app).await;
    }
    // As the player really writes it, when Wisp has seen it (a server looks names up in lower
    // case, and for offline players the name's case decides who it is).
    let name = written_as(&app, &name);
    if add {
        crate::learn_name(&app, &name);
        forget_removal(&dir, list, &name);
    }
    match process_of(&app, &id).filter(|process| !process.state().is_over()) {
        Some(process) => {
            process.send(&list.command(add, &name)).await.map_err(|error| error.to_string())?;
            // The server writes its file a moment later.
            tokio::time::sleep(Duration::from_millis(400)).await;
            settle_list(&app, &id, &dir, list, &name, add, &process).await;
        }
        None if add => {
            let online = Properties::read(&dir).get("online-mode").is_none_or(|value| value.trim() == "true");
            let entry = if online && !signs_in_through_wisp() {
                players::mojang_profile(&app.state::<Network>().client, &name).await?.ok_or(format!("Mojang has no player called {name}."))?
            } else {
                players::Entry { uuid: wisp_core::accounts::offline_uuid(&name), name: name.clone() }
            };
            players::add(&dir, list, &entry.name, &entry.uuid, now_ms()).map_err(|error| error.to_string())?;
        }
        None => {
            // Every entry under the name, however the server wrote it.
            let entries: Vec<String> = players::read(&dir, list).into_iter().filter(|entry| entry.name.eq_ignore_ascii_case(&name)).map(|entry| entry.name).collect();
            for entry in entries {
                players::remove(&dir, list, &entry).map_err(|error| error.to_string())?;
            }
        }
    }
    emit(&app, &id, Change::Changed);
    get_server_players(id, app).await
}

/// Keeps whoever runs a server on its whitelist: the account they play with here. Also while the
/// whitelist is off, so turning it on (which sends out everyone who isn't on it) never sends out
/// the owner.
async fn let_owner_in(app: &AppHandle, id: &str, dir: &std::path::Path) {
    let Some(account) = app.state::<Paths>().accounts().active().filter(|account| wisp_core::accounts::valid_username(&account.name)) else {
        return;
    };
    // A server that checks nobody's account makes their UUID from the name.
    let checked = Properties::read(dir).get("online-mode").is_none_or(|value| value.trim() == "true");
    let uuid = if checked { account.uuid } else { wisp_core::accounts::offline_uuid(&account.name) };
    crate::learn_name(app, &account.name);
    let added = if process_of(app, id).is_some_and(|process| !process.state().is_over()) {
        if players::has(dir, List::Whitelist, &uuid) {
            return;
        }
        set_server_player(id.to_string(), List::Whitelist, account.name.clone(), true, app.clone()).await.map(|_| true)
    } else {
        players::let_in(dir, &account.name, &uuid).map_err(|error| error.to_string())
    };
    match added {
        Ok(true) => netlog(app, Some(id), Level::Info, "players", &format!("Put you ({}) on the whitelist: it's your server.", account.name)),
        Ok(false) => {}
        Err(message) => netlog(app, Some(id), Level::Warn, "players", &format!("Couldn't put you ({}) on the whitelist: {message}", account.name)),
    }
}

/// A name as the player really writes it: as Wisp has seen it written, else as typed.
fn written_as(app: &AppHandle, typed: &str) -> String {
    crate::known_names(app).read().unwrap_or_else(|poisoned| poisoned.into_inner()).written(typed).map_or_else(|| typed.to_string(), str::to_string)
}

/// After a list command on a running server: what it wrote, put right where it can be now.
/// A server looks names up in lower case; on an offline-mode server (which doesn't ask Wisp's
/// skin server) a name never seen there becomes a made-up lower-case player. The whitelist can be
/// reloaded, so it's fixed at once; operators and bans are put right when the player joins (see
/// `players_changed`) and in the file when the server next starts. A removal that left an entry
/// under another case behind (the server can't find it) is done when the server next starts.
async fn settle_list(app: &AppHandle, id: &str, dir: &std::path::Path, list: List, name: &str, add: bool, process: &ServerProcess) {
    let entries = players::read(dir, list);
    if add {
        if !players::named_otherwise(dir, list, name) {
            return;
        }
        let real = name.to_string();
        if list == List::Whitelist && players::repair(dir, list, &|found| found.eq_ignore_ascii_case(&real).then(|| real.clone())).unwrap_or(0) > 0 {
            let _ = process.send("whitelist reload").await;
            netlog(app, Some(id), Level::Info, "names", &format!("The server wrote {name} in lower case; Wisp put the whitelist right."));
        } else {
            netlog(app, Some(id), Level::Info, "names", &format!("The server wrote {name} in lower case (it hasn't seen them yet). Wisp puts it right when {name} joins."));
        }
    } else if entries.iter().any(|entry| entry.name.eq_ignore_ascii_case(name)) {
        remember_removal(dir, list, name);
    }
}

/// Where removals the running server couldn't do wait for its next start.
fn removals_path(dir: &std::path::Path) -> PathBuf {
    dir.join(".wisp-removed.json")
}

fn read_removals(dir: &std::path::Path) -> Vec<(List, String)> {
    std::fs::read(removals_path(dir)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn write_removals(dir: &std::path::Path, removals: &[(List, String)]) {
    let path = removals_path(dir);
    if removals.is_empty() {
        let _ = std::fs::remove_file(path);
    } else if let Ok(bytes) = serde_json::to_vec(removals) {
        let _ = std::fs::write(path, bytes);
    }
}

fn remember_removal(dir: &std::path::Path, list: List, name: &str) {
    let mut removals = read_removals(dir);
    if !removals.iter().any(|(on, removed)| *on == list && removed.eq_ignore_ascii_case(name)) {
        removals.push((list, name.to_string()));
        write_removals(dir, &removals);
    }
}

fn forget_removal(dir: &std::path::Path, list: List, name: &str) {
    let mut removals = read_removals(dir);
    let before = removals.len();
    removals.retain(|(on, removed)| !(*on == list && removed.eq_ignore_ascii_case(name)));
    if removals.len() != before {
        write_removals(dir, &removals);
    }
}

/// Before a server starts: its lists put right (names the server wrote in lower case, removals it
/// couldn't do while running), and the names it has seen learned.
fn tidy_lists(app: &AppHandle, id: &str, dir: &std::path::Path) {
    for name in players::cached_names(dir) {
        crate::learn_name(app, &name);
    }
    for (list, name) in read_removals(dir) {
        let entries: Vec<String> = players::read(dir, list).into_iter().filter(|entry| entry.name.eq_ignore_ascii_case(&name)).map(|entry| entry.name).collect();
        for entry in entries {
            let _ = players::remove(dir, list, &entry);
        }
    }
    write_removals(dir, &[]);
    // Servers that check names with Mojang have Mojang's UUIDs: nothing to put right there.
    let checked_by_mojang = !signs_in_through_wisp() && Properties::read(dir).get("online-mode").is_none_or(|value| value.trim() == "true");
    if checked_by_mojang {
        return;
    }
    let names = crate::known_names(app);
    let written = |name: &str| names.read().unwrap_or_else(|poisoned| poisoned.into_inner()).written(name).map(str::to_string);
    for list in [List::Ops, List::Whitelist, List::Banned] {
        if let Ok(fixed) = players::repair(dir, list, &written)
            && fixed > 0
        {
            netlog(app, Some(id), Level::Info, "names", &format!("Put right {fixed} name(s) on the {} the server had written in lower case.", list_name(list)));
        }
    }
}

fn list_name(list: List) -> &'static str {
    match list {
        List::Whitelist => "whitelist",
        List::Ops => "operators",
        List::Banned => "bans",
    }
}

/// Players who just joined: their names learned as they write them, and any list entry the
/// server made up for them in lower case done again properly (now that the server knows them, the
/// same command finds the right player).
async fn players_changed(app: &AppHandle, id: &str, joined: Vec<String>) {
    let Some(dir) = store(&app.state::<Paths>()).dir_of(id) else {
        return;
    };
    for name in joined {
        netlog(app, Some(id), Level::Info, "players", &format!("{name} joined the game."));
        if name.starts_with('.') {
            phones::joined(app, id, &name).await;
            roles::joined(app, id, &name).await;
            continue;
        }
        crate::learn_name(app, &name);
        roles::joined(app, id, &name).await;
        for list in [List::Ops, List::Whitelist, List::Banned] {
            if players::named_otherwise(&dir, list, &name)
                && let Some(process) = process_of(app, id)
            {
                let _ = process.send(&list.command(true, &name)).await;
                netlog(app, Some(id), Level::Info, "names", &format!("{name} was on the {} under another case; Wisp added them again as {name}.", list_name(list)));
            }
        }
    }
}

/// Replaces the server's world with a copy of a singleplayer world (the old one is kept in the
/// server's folder, and as a restore point).
#[tauri::command]
pub async fn set_server_world(id: String, source: WorldSource, app: AppHandle) -> Result<HostedView, String> {
    if is_live(&app, &id) {
        return Err(STOP_FIRST.into());
    }
    if crate::library::busy(&app.state::<Launches>(), &source.instance_id) {
        return Err("Close the game first: the world is open in it.".into());
    }
    let paths = app.state::<Paths>();
    let store = store(&paths);
    let server = store.get(&id).ok_or(GONE)?;
    let dir = store.dir_of(&id).ok_or(GONE)?;
    let game_dir = paths.instances().game_dir(&source.instance_id).ok_or("That instance no longer exists.")?;
    let from = wisp_core::worlds::world_dir(&game_dir, &source.folder).ok_or("That world no longer exists.")?;
    let host = paths.accounts().active().map(|account| account.uuid);
    let snapshots = restore_points(&paths);
    let key = snapshot_key(&id);
    blocking(move || {
        let current = dir.join(world::WORLD);
        if current.join("level.dat").is_file() {
            snapshots
                .create(&current, NewSnapshot { instance_id: &key, world: world::WORLD, name: &server.name, reason: SnapshotReason::Manual, label: Some("Before the world was replaced".into()), now: now_ms() })
                .map_err(|error| error.to_string())?;
        }
        world::import(&from, &dir, host.as_deref()).map(|_| ()).map_err(|error| format!("Couldn't copy the world: {error}"))
    })
    .await?;
    emit(&app, &id, Change::Changed);
    get_hosted_server(id, app).await
}

#[tauri::command]
pub async fn get_server_backups(id: String, app: AppHandle) -> Result<Vec<Summary>, String> {
    let snapshots = restore_points(&app.state::<Paths>());
    let key = snapshot_key(&id);
    blocking(move || Ok(snapshots.for_world(&key, world::WORLD))).await
}

#[tauri::command]
pub async fn back_up_server(id: String, app: AppHandle) -> Result<Summary, String> {
    let paths = app.state::<Paths>();
    let store = store(&paths);
    let server = store.get(&id).ok_or(GONE)?;
    let world_dir = store.dir_of(&id).ok_or(GONE)?.join(world::WORLD);
    if !world_dir.join("level.dat").is_file() {
        return Err("The server has no world yet: it makes one the first time it starts.".into());
    }
    // A running server is asked to write everything out first.
    crate::spectate::hold(&app, &id, true);
    if let Some(process) = process_of(&app, &id) {
        let _ = process.send("save-all flush").await;
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    let snapshots = restore_points(&paths);
    let key = snapshot_key(&id);
    let made = blocking(move || {
        snapshots
            .create(&world_dir, NewSnapshot { instance_id: &key, world: world::WORLD, name: &server.name, reason: SnapshotReason::Manual, label: None, now: now_ms() })
            .map_err(|error| error.to_string())
    })
    .await;
    crate::spectate::hold(&app, &id, false);
    made
}

#[tauri::command]
pub async fn restore_server_backup(id: String, backup: String, app: AppHandle) -> Result<(), String> {
    if is_live(&app, &id) {
        return Err(STOP_FIRST.into());
    }
    let paths = app.state::<Paths>();
    let store = store(&paths);
    let name = store.get(&id).ok_or(GONE)?.name;
    let world_dir = store.dir_of(&id).ok_or(GONE)?.join(world::WORLD);
    let snapshots = restore_points(&paths);
    let key = snapshot_key(&id);
    blocking(move || {
        if !snapshots.for_world(&key, world::WORLD).iter().any(|summary| summary.id == backup) {
            return Err("That backup belongs to another server.".to_string());
        }
        // The world as it is goes into the backups first, so going back can be undone.
        if world_dir.join("level.dat").is_file() {
            snapshots
                .create(&world_dir, NewSnapshot { instance_id: &key, world: world::WORLD, name: &name, reason: SnapshotReason::BeforeRestore, label: Some("Before going back to an older backup".into()), now: now_ms() })
                .map_err(|error| error.to_string())?;
        }
        snapshots.restore(&backup, &world_dir).map(|_| ()).map_err(|error| error.to_string())
    })
    .await?;
    emit(&app, &id, Change::Changed);
    Ok(())
}

// ── Playing on your own server ──

/// Starts the game straight into one of your servers, with the instance it's played with (made
/// from the server's mods the first time, when it has none).
#[tauri::command]
pub async fn play_hosted_server(id: String, app: AppHandle) -> Result<String, String> {
    let paths = app.state::<Paths>();
    let store = store(&paths);
    let server = store.get(&id).ok_or(GONE)?;
    let port = store.port_of(&id).unwrap_or(core_hosting::DEFAULT_PORT);
    let instances = paths.instances();
    let instance_id = match server.instance_id.as_deref().filter(|instance| instances.get(instance).is_some()) {
        Some(instance) => instance.to_string(),
        None => {
            let made = instances
                .create(NewInstance { name: server.name.clone(), game_version: server.game_version.clone(), loader: server.loader, loader_version: server.loader_version.clone(), icon: server.icon.clone() }, server.loader_version.clone(), now_ms())
                .map_err(|error| error.to_string())?;
            let dir = store.dir_of(&id).ok_or(GONE)?;
            let game_dir = instances.game_dir(&made.id).ok_or(GONE)?;
            blocking(move || {
                std::fs::create_dir_all(game_dir.join("mods")).map_err(|error| error.to_string())?;
                for entry in std::fs::read_dir(dir.join("mods")).into_iter().flatten().flatten() {
                    if entry.file_name().to_string_lossy().ends_with(".jar") {
                        if !wisp_core::share::put_same(&entry.path(), &game_dir.join("mods").join(entry.file_name())) {
                            return Err(format!("Couldn't copy {}.", entry.file_name().to_string_lossy()));
                        }
                    }
                }
                Ok(())
            })
            .await?;
            store.update(&id, |server| server.instance_id = Some(made.id.clone())).map_err(|error| error.to_string())?;
            made.id
        }
    };
    // They may have switched accounts since the server started.
    let_owner_in(&app, &id, &store.dir_of(&id).ok_or(GONE)?).await;
    // In the game's own list too (which the game itself writes while it's open).
    if !crate::library::busy(&app.state::<Launches>(), &instance_id)
        && let Some(game_dir) = instances.game_dir(&instance_id)
    {
        keep_in_list(&app, &game_dir, &server.name, &format!("127.0.0.1:{port}"), None, false);
    }
    launch(&app, &instance_id, format!("127.0.0.1:{port}")).await?;
    Ok(instance_id)
}

async fn launch(app: &AppHandle, instance_id: &str, address: String) -> Result<(), String> {
    crate::start_instance(
        instance_id.to_string(),
        None,
        Some(address),
        app.clone(),
        app.state::<Paths>(),
        app.state::<SettingsState>(),
        app.state::<Network>(),
        app.state::<Launches>(),
        app.state::<crate::SkinServerState>(),
    )
    .await
}

// ── Friends: invites, presence, letting them in ──

/// What friends see of a server.
fn card(app: &AppHandle, server: &HostedServer) -> ServerCard {
    let paths = app.state::<Paths>();
    let dir = store(&paths).root().join(&server.id);
    let properties = Properties::read(&dir);
    let process = process_of(app, &server.id);
    ServerCard {
        id: server.id.clone(),
        name: server.name.clone(),
        game_version: server.game_version.clone(),
        loader: server.loader.as_str().to_string(),
        loader_version: server.loader_version.clone(),
        online: process.as_ref().is_some_and(|process| process.state() == RunState::Running),
        starting: process.as_ref().is_some_and(|process| process.state() == RunState::Starting),
        players: process.as_ref().map_or(0, |process| process.players().len() as u32),
        max_players: properties.get("max-players").and_then(|value| value.trim().parse().ok()).unwrap_or(20),
        mods: core_hosting::mod_count(&dir) as u32,
        software: server.software.map(|software| software.as_str().to_string()),
        skin_key: skin_key_of(app, &server.id),
        phones: phones::address(app, server),
    }
}

/// The key a running server's skins are signed with, once it's ready for joins.
fn skin_key_of(app: &AppHandle, id: &str) -> Option<String> {
    lock(&app.state::<Hosting>().live).get(id).and_then(|live| live.service.skin_key.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone())
}

/// The servers a friend can join, up or on their way up, for their presence.
pub fn cards_for(app: &AppHandle, friend: &str) -> Vec<ServerCard> {
    let Some(paths) = app.try_state::<Paths>() else {
        return Vec::new();
    };
    let running: Vec<String> = lock(&app.state::<Hosting>().live)
        .iter()
        .filter(|(_, live)| live.process.as_ref().is_some_and(|process| matches!(process.state(), RunState::Running | RunState::Starting)))
        .map(|(id, _)| id.clone())
        .collect();
    let store = store(&paths);
    running
        .iter()
        .filter_map(|id| store.get(id))
        .filter(|server| server.friends_join || server.invited.iter().any(|code| code == friend))
        .map(|server| card(app, &server))
        .collect()
}

#[tauri::command]
pub async fn invite_to_server(id: String, code: String, app: AppHandle) -> Result<HostedView, String> {
    let store = store(&app.state::<Paths>());
    let server = store.get(&id).ok_or(GONE)?;
    let card = card(&app, &server);
    social::send(&app, &code, &Message::ServerInvite { server: card.clone() }).await?;
    social::note_server_invite(&app, &code, card);
    let server = store
        .update(&id, |server| {
            if !server.invited.contains(&code) {
                server.invited.push(code.clone());
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(view(&app, server))
}

/// The host's side of an ask to join: checks the friend may, lets them in, and answers with the
/// way to reach this computer.
pub async fn answer_join(app: &AppHandle, from: String, server_id: String, session: String, offer: Offer, player: Option<Player>) {
    // Still starting: wait for it a little (the asker waits ANSWER_WITHIN), then tell them it's on
    // its way, and their Wisp asks again until it's up.
    let asker = social::friend_name(app, &from);
    netlog(app, Some(&server_id), Level::Info, "join", &format!("{asker} asked to join (through the friends relays)."));
    if !up_within(app, &server_id, STARTING_WAIT).await {
        let name = store(&app.state::<Paths>()).get(&server_id).map_or_else(|| "The server".to_string(), |server| server.name);
        netlog(app, Some(&server_id), Level::Info, "join", &format!("Told {asker} the server is still starting; their Wisp asks again every few seconds."));
        let answer = Message::JoinAnswer { session, offer: None, server: None, error: Some(format!("{name} is still starting. Try again in a minute.")), starting: true };
        let _ = social::send(app, &from, &answer).await;
        return;
    }
    let answer = match let_in(app, &from, &server_id, &offer, player.as_ref()).await {
        Ok((offer, server)) => Message::JoinAnswer { session, offer: Some(offer), server: Some(server), error: None, starting: false },
        Err(error) => {
            netlog(app, Some(&server_id), Level::Warn, "join", &format!("Turned {asker} away: {error}"));
            Message::JoinAnswer { session, offer: None, server: None, error: Some(error), starting: false }
        }
    };
    if let Err(error) = social::send(app, &from, &answer).await {
        netlog(app, Some(&server_id), Level::Problem, "join", &format!("Couldn't send {asker} the answer (the friends relays didn't take it): {error}"));
    }
}

/// How long the host holds an ask for a server that's starting before saying so.
const STARTING_WAIT: Duration = Duration::from_secs(25);
/// How long a friend's Wisp keeps asking while a server starts.
const STARTING_PATIENCE: Duration = Duration::from_secs(5 * 60);

/// False while the server is still starting after `wait`; true once it's up, or if it isn't
/// starting at all (then joining says why).
async fn up_within(app: &AppHandle, server_id: &str, wait: Duration) -> bool {
    let Some(process) = process_of(app, server_id) else {
        return true;
    };
    let mut state = process.watch_state();
    let up = tokio::time::timeout(wait, state.wait_for(|state| *state != RunState::Starting)).await;
    up.is_ok()
}

async fn let_in(app: &AppHandle, from: &str, server_id: &str, offer: &Offer, player: Option<&Player>) -> Result<(Offer, ServerCard), String> {
    let paths = app.state::<Paths>();
    let store = store(&paths);
    let server = store.get(server_id).ok_or("That server isn't there anymore.")?;
    if !server.friends_join && !server.invited.iter().any(|code| code == from) {
        return Err(format!("{} is invite-only.", server.name));
    }
    let process = process_of(app, server_id).filter(|process| process.state() == RunState::Running).ok_or(format!("{} isn't running right now.", server.name))?;
    if let Some(player) = player.filter(|player| wisp_core::accounts::valid_username(&player.name)) {
        crate::learn_name(app, &player.name);
    }
    // The skin server answers for them from now on (their skin comes over the link).
    if signs_in_through_wisp() && let Some(player) = player.filter(|player| wisp_core::accounts::valid_username(&player.name)) {
        let uuid = player.uuid.replace('-', "").to_ascii_lowercase();
        let guests = app.state::<crate::SkinServerState>().1.clone();
        guests
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(uuid.clone())
            .and_modify(|guest| guest.name = player.name.clone())
            .or_insert_with(|| wisp_core::skin_server::Player { uuid: uuid.clone(), name: player.name.clone(), skin: None });
    }
    // Let them in by name, when the server keeps a whitelist.
    let whitelist = Properties::read(&store.root().join(server_id)).get("white-list").is_some_and(|value| value.trim() == "true");
    if whitelist && let Some(player) = player.filter(|player| wisp_core::accounts::valid_username(&player.name)) {
        let _ = process.send(&format!("whitelist add {}", player.name)).await;
    }
    chat::link_of(server_id, &offer.fingerprint, from);
    let answer = open_link_to(app, &server, offer, player).await?;
    let first_time = {
        let hosting = app.state::<Hosting>();
        let mut live = lock(&hosting.live);
        match live.get_mut(server_id) {
            Some(live) if !live.friends.iter().any(|friend| friend == from) => {
                live.friends.push(from.to_string());
                true
            }
            _ => false,
        }
    };
    if first_time {
        let name = social::friend_name(app, from);
        notify(app, Notification::new(format!("joining:{server_id}:{from}:{}", now_ms()), Category::Servers, format!("{name} is joining {}", server.name), now_ms()).actor(from).target(Target::HostedServer { server_id: server_id.to_string() }));
    }
    netlog(app, Some(server_id), Level::Info, "join", &format!("Let {} in. Ways to reach this computer sent: {}.", social::friend_name(app, from), describe_doors(&answer.doors)));
    emit(app, server_id, Change::Changed);
    Ok((answer, card(app, &server)))
}

/// Where friends' Wisps can come in through the server's door, nearest first: the same network,
/// the router's opening, the address people join from anywhere.
fn doors_of(app: &AppHandle, server: &HostedServer) -> Vec<String> {
    let port = store(&app.state::<Paths>()).port_of(&server.id).unwrap_or(core_hosting::DEFAULT_PORT);
    let mut doors = Vec::new();
    if let Some(lan) = tunnel::lan_address() {
        doors.push(format!("{lan}:{port}"));
    }
    if let Some(mapping) = lock(&app.state::<Hosting>().live).get(&server.id).and_then(|live| live.port_mapping.clone()) {
        doors.push(mapping.external().to_string());
    }
    if let Some(address) = server.address.as_deref().map(str::trim).filter(|address| !address.is_empty()) {
        // With its port first: a friend whose DNS won't say which port it uses still gets in.
        doors.extend(wisp_core::servers::with_port(address));
        doors.push(address.to_string());
    }
    let mut seen = HashSet::new();
    doors.retain(|door| seen.insert(door.clone()));
    doors
}

/// Gets a running server ready for Wisp joins, through its door and the link alike: the list of
/// its mods and their files, the skin service players sign in through, and who may join by its
/// address (whoever its whitelist lets in). Done once per run.
async fn ready_for_joins(app: &AppHandle, server: &HostedServer) -> Result<(), String> {
    let service = lock(&app.state::<Hosting>().live).get(&server.id).map(|entry| entry.service.clone()).ok_or("The server stopped.")?;
    if !service.manifest.read().unwrap_or_else(|poisoned| poisoned.into_inner()).is_empty() {
        return Ok(());
    }
    // Players' games sign in and fetch skins from this computer's skin server.
    let mut skin_port = None;
    if signs_in_through_wisp()
        && let Some(skins) = crate::skin_server(app).await
    {
        skin_port = Some(skins.port);
        *service.skins.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), skins.port));
        *service.skin_key.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(skins.public_key.clone());
        let guests = app.state::<crate::SkinServerState>().1.clone();
        *service.on_player.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(move |upload: Upload| {
            if !wisp_core::accounts::valid_username(&upload.name) {
                return;
            }
            use base64::Engine;
            let skin = upload
                .png
                .as_deref()
                .and_then(|png| base64::engine::general_purpose::STANDARD.decode(png).ok())
                .filter(|png| wisp_core::skin_server::valid_skin(png))
                .map(|png| wisp_core::skin_server::Skin { png, slim: upload.slim });
            let player = wisp_core::skin_server::Player { uuid: upload.uuid.clone(), name: upload.name.clone(), skin };
            guests.write().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(upload.uuid, player);
        }));
    }
    // Joining by address: whoever the server itself would let in.
    {
        let app = app.clone();
        let id = server.id.clone();
        *service.on_ask.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(move |ask: &tunnel::Ask| admits(&app, &id, &ask.name, &ask.uuid).is_ok()));
    }
    let (manifest, files) = pack_for(app, server, skin_port).await?;
    *service.files.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = files;
    *service.manifest.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = manifest;
    Ok(())
}

/// Whether the server lets a player in by name (joining by address or code): not banned, and on
/// its whitelist when it keeps one. Their skin is taken from then on (builds that sign in through
/// Wisp).
fn admits(app: &AppHandle, id: &str, name: &str, uuid: &str) -> Result<(), String> {
    let uuid = uuid.replace('-', "").to_ascii_lowercase();
    if !wisp_core::accounts::valid_username(name) || uuid.len() != 32 {
        return Err("That account's name can't join servers.".into());
    }
    crate::learn_name(app, name);
    let dir = store(&app.state::<Paths>()).dir_of(id).ok_or(GONE)?;
    if players::read(&dir, List::Banned).iter().any(|entry| entry.name.eq_ignore_ascii_case(name)) {
        return Err(format!("{name} is banned from this server."));
    }
    let whitelist_on = Properties::read(&dir).get("white-list").is_some_and(|value| value.trim() == "true");
    let whitelisted = || [List::Whitelist, List::Ops].into_iter().any(|list| players::read(&dir, list).iter().any(|entry| entry.name.eq_ignore_ascii_case(name)));
    if whitelist_on && !whitelisted() {
        return Err(format!("This server only takes players on its whitelist. Ask whoever runs it to add {name}."));
    }
    if signs_in_through_wisp() {
        let guests = app.state::<crate::SkinServerState>().1.clone();
        guests
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(uuid.clone())
            .and_modify(|guest| guest.name = name.to_string())
            .or_insert_with(|| wisp_core::skin_server::Player { uuid: uuid.clone(), name: name.to_string(), skin: None });
    }
    Ok(())
}

/// Opens the server's link to a player whose ask was let in: their computer may connect (and is
/// dialled too, past a strict router on their side), and their skin comes over it. The offer to
/// answer with, doors and all.
async fn open_link_to(app: &AppHandle, server: &HostedServer, offer: &Offer, player: Option<&Player>) -> Result<Offer, String> {
    let (endpoint, service) = link_for(app, server).await?;
    endpoint.allow(&offer.fingerprint);
    if signs_in_through_wisp() && let Some(player) = player.filter(|player| wisp_core::accounts::valid_username(&player.name)) {
        let uuid = player.uuid.replace('-', "").to_ascii_lowercase();
        service.players.write().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(offer.fingerprint.to_ascii_lowercase(), uuid);
    }
    {
        let endpoint = endpoint.clone();
        let offer = offer.clone();
        let (app, id, who) = (app.clone(), server.id.clone(), player.map_or_else(|| "a friend".to_string(), |player| player.name.clone()));
        tauri::async_runtime::spawn(async move {
            match endpoint.connect(&offer).await {
                Ok(link) => {
                    netlog(&app, Some(&id), Level::Info, "link", &format!("Direct link to {who}'s computer open."));
                    link.serve(service).await;
                }
                Err(error) => netlog(&app, Some(&id), Level::Warn, "link", &format!("No direct link to {who}'s computer ({error}). They can still come in through the server's door (its address or the router's opening).")),
            }
        });
    }
    let mut answer = endpoint.offer();
    if let Some(address) = server.address.as_deref().and_then(|address| wisp_core::servers::ServerAddress::parse(address).ok()) {
        let _ = tokio::time::timeout(Duration::from_secs(3), wisp_core::servers::resolve(&address)).await;
    }
    answer.doors = doors_of(app, server);
    Ok(answer)
}

/// The server's link, opened the first time a friend asks: the socket, the routers asked, and
/// the instance's mod list ready to hand out.
async fn link_for(app: &AppHandle, server: &HostedServer) -> Result<(Arc<Endpoint>, Arc<Service>), String> {
    let hosting = app.state::<Hosting>();
    let _opening = hosting.opening.lock().await;
    let (existing, service, keys) = {
        let live = lock(&hosting.live);
        let entry = live.get(&server.id).ok_or("The server stopped.")?;
        (entry.link.clone(), entry.service.clone(), entry.keys.clone())
    };
    if let Some(endpoint) = existing {
        return Ok((endpoint, service));
    }
    ready_for_joins(app, server).await?;
    let endpoint = Arc::new(Endpoint::open_with(OpenOptions::default(), keys).await.map_err(|error| error.to_string())?);
    let accepting = {
        let endpoint = endpoint.clone();
        let service = service.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(link) = endpoint.accept().await {
                let service = service.clone();
                tauri::async_runtime::spawn(async move { link.serve(service).await });
            }
        })
    };
    let renewing = {
        let endpoint = endpoint.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(tunnel::upnp::LEASE / 2).await;
                endpoint.renew().await;
            }
        })
    };
    let mut live = lock(&hosting.live);
    let Some(entry) = live.get_mut(&server.id) else {
        accepting.abort();
        renewing.abort();
        let endpoint = endpoint.clone();
        tauri::async_runtime::spawn(async move { endpoint.close().await });
        return Err("The server stopped.".into());
    };
    entry.link = Some(endpoint.clone());
    entry.tasks.extend([accepting, renewing]);
    Ok((endpoint, service))
}

/// The list friends get (the instance's mods, or the server's own), and where each file is.
async fn pack_for(app: &AppHandle, server: &HostedServer, skin_port: Option<u16>) -> Result<(Vec<u8>, HashMap<String, PathBuf>), String> {
    let paths = app.state::<Paths>();
    let network = app.state::<Network>();
    let (mut pack, base) = match server.instance_id.as_deref().and_then(|id| paths.instances().dir_of(id)) {
        Some(instance_dir) => {
            crate::instance_page::awake(app, server.instance_id.as_deref().unwrap_or_default()).await?;
            let scan = crate::instance_page::scanned(&network, &instance_dir).await?;
            (Pack::from_instance(server, &scan.shareable()), instance_dir.join(GAME_DIR))
        }
        None => {
            let dir = store(&paths).dir_of(&server.id).ok_or(GONE)?;
            let read = server.clone();
            let from = dir.clone();
            (blocking(move || Ok(Pack::from_server_mods(&read, &from))).await?, dir)
        }
    };
    // Files Modrinth serves are downloaded from Modrinth, not the host's connection.
    let unknown: Vec<String> = pack.files.iter().filter(|file| file.url.is_none()).map(|file| file.sha1.clone()).collect();
    if let Ok(found) = wisp_core::modrinth::versions_by_hashes(&network.client, &unknown).await {
        for file in pack.files.iter_mut().filter(|file| file.url.is_none()) {
            file.url = found.get(&file.sha1).and_then(|version| version.files.iter().find(|candidate| candidate.sha1.as_deref() == Some(file.sha1.as_str()))).map(|candidate| candidate.url.clone());
        }
        // A server's own mods: players don't get the ones Modrinth says never run in the game.
        if server.instance_id.is_none() {
            let ids: Vec<String> = found.values().map(|version| version.project_id.clone()).collect::<HashSet<_>>().into_iter().collect();
            if let Ok(projects) = wisp_core::modrinth::projects(&network.client, &ids).await {
                let server_only: HashSet<String> = projects.into_iter().filter(|project| project.client_side == "unsupported").map(|project| project.id).collect();
                pack.files.retain(|file| found.get(&file.sha1).is_none_or(|version| !server_only.contains(&version.project_id)));
            }
        }
    }
    let mut pack = pack.cleaned();
    pack.skin_port = skin_port;
    let files = pack.files.iter().map(|file| (file.sha1.clone(), base.join(&file.path))).collect();
    Ok((serde_json::to_vec(&pack).map_err(|error| error.to_string())?, files))
}

// ── Joining a friend's server ──

// ── What joins did, for looking into one that failed ──

/// Writes down what happened in the connection log (see `connections`), under a server when it's
/// about one hosted here.
fn netlog(app: &AppHandle, server: Option<&str>, level: Level, area: &str, text: &str) {
    connections::note(app, server, level, area, text);
}

/// The last steps of joins, newest last, for "Copy details" when a join fails.
#[tauri::command]
pub async fn get_join_log(app: AppHandle) -> Result<Vec<String>, String> {
    Ok(connections::recent_join_lines(&app))
}

/// A hosted server's name, for the connection log.
pub fn server_name(app: &AppHandle, id: &str) -> Option<String> {
    store(&app.state::<Paths>()).get(id).map(|server| server.name)
}

/// A friend code shortened for logs.
fn short(code: &str) -> String {
    wisp_core::social::short_code(code)
}

fn notify(app: &AppHandle, notification: Notification) {
    crate::notifications::push(app, notification, false);
}

/// What a join is doing, for the screen.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JoinProgress {
    code: String,
    server_id: String,
    /// "asking", "connecting", "mods", "launching", "done" or "failed".
    step: &'static str,
    done_bytes: u64,
    total_bytes: u64,
    message: Option<String>,
    /// When it failed: what most likely went wrong, and the report to send the host.
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<wisp_core::netlog::JoinReport>,
}

/// A join failed: its report made (kept for sending), and the page told, report and all.
fn failed(app: &AppHandle, trail: &connections::Trail, mut progress: JoinProgress) {
    let error = progress.message.clone().unwrap_or_default();
    progress.report = Some(connections::report_failure(app, trail, &error));
    let _ = app.emit(JOIN_EVENT, progress);
}

/// Ways in, in words for the log: "192.168.0.10:25565 (same network), wap-eating.tun.ply.gg
/// (public)".
fn describe_doors(doors: &[String]) -> String {
    if doors.is_empty() {
        return "none besides a direct link".to_string();
    }
    doors.iter().map(|door| format!("{door} ({})", if is_private_door(door) { "same network" } else { "public" })).collect::<Vec<_>>().join(", ")
}

/// Reads a failure setting up the game here as a cause: files that didn't come, or this computer.
fn setup_why(error: &str) -> Why {
    if error.contains("Couldn't get ") || error.contains("download") || error.contains("Download") {
        Why::Files { error: error.to_string() }
    } else if error.contains("Update") && error.contains("Wisp") {
        Why::OldWisp
    } else {
        Why::Setup { error: error.to_string() }
    }
}

/// The answer to an ask to join, from the friends channel.
pub fn answered(app: &AppHandle, session: &str, answer: Answer) {
    if let Some(waiting) = lock(&app.state::<Hosting>().asks).remove(session) {
        let _ = waiting.send(answer);
    }
}

/// Which instance plays each friend's server, and what joining put in it.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct JoinedRecord {
    instance_id: String,
    /// Files the joins put in its game folder (path → SHA-1).
    files: HashMap<String, String>,
    /// Its address in that instance's server list; on this computer when only Wisp can reach it.
    address: String,
    /// How it was joined, to join it that way again.
    way: Option<JoinWay>,
    /// When it was last joined (unix ms).
    joined_at: i64,
}

/// A way into someone's server that Wisp can take again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum JoinWay {
    Friend { code: String, server_id: String },
    Code { code: String },
}

/// The address a joined server goes in the game's list with: a name (a tunnel's, which stays the
/// same) before a bare public address. None when only Wisp can reach it.
fn lasting_address(doors: &[String]) -> Option<String> {
    let public: Vec<(&String, ServerAddress)> = doors.iter().filter(|door| !is_private_door(door)).filter_map(|door| Some((door, ServerAddress::parse(door).ok()?))).collect();
    let named = |address: &ServerAddress| address.host.parse::<IpAddr>().is_err();
    public
        .iter()
        .find(|(_, address)| named(address) && address.port.is_none())
        .or_else(|| public.iter().find(|(_, address)| named(address)))
        .or_else(|| public.first())
        .map(|(door, _)| door.to_string())
}

/// What Wisp knows about the servers in the instances' lists: which are hosted here, which only
/// Wisp can get into, and when it last joined them (the game says it joined this computer).
pub fn know_servers(paths: &Paths, servers: &mut [ServerSummary]) {
    let store = store(paths);
    let hosted: HashSet<String> = store.list().iter().filter_map(|server| store.port_of(&server.id)).map(|port| format!("127.0.0.1:{port}")).collect();
    let joined = read_joined(paths);
    for server in servers.iter_mut() {
        let key = wisp_core::servers::address_key(&server.address);
        for record in joined.values().filter(|record| !record.address.is_empty() && wisp_core::servers::address_key(&record.address) == key) {
            server.last_played = server.last_played.max(Some(record.joined_at));
            if wisp_core::servers::is_here(&record.address) && record.way.is_some() {
                server.kind = ServerKind::ThroughWisp;
                server.name = server.name.trim_end_matches(wisp_core::servers::FROM_WISP).to_string();
            }
        }
        if server.kind == ServerKind::Listed && key.is_some_and(|key| hosted.contains(&key)) {
            server.kind = ServerKind::HostedHere;
        }
    }
    servers.sort_by_key(|server| std::cmp::Reverse(server.last_played.unwrap_or(0)));
}

/// How a server in an instance's list was joined through Wisp, when it was.
pub fn joined_through(app: &AppHandle, instance_id: &str, address: &str) -> Option<JoinWay> {
    let key = wisp_core::servers::address_key(address)?;
    read_joined(&app.state::<Paths>()).into_values().find(|record| record.instance_id == instance_id && wisp_core::servers::address_key(&record.address).as_ref() == Some(&key))?.way
}

/// Play on a server in an instance's list that only Wisp can get into: joins it the way it was
/// joined before. None for any other server.
pub async fn play_through_wisp(app: &AppHandle, instance_id: &str, address: &str) -> Option<Result<(), String>> {
    if !wisp_core::servers::is_here(address) {
        return None;
    }
    let way = joined_through(app, instance_id, address)?;
    if crate::library::busy(&app.state::<Launches>(), instance_id) {
        return Some(Err("It's already running.".into()));
    }
    Some(match way {
        JoinWay::Friend { code, server_id } => join_friend_server(code, server_id, app.clone()).await.map(|_| ()),
        JoinWay::Code { code } => match join_server_code(code, false, app.clone()).await {
            Ok(AddressJoin::Joined { .. }) => Ok(()),
            Ok(AddressJoin::NeedsConsent { server, .. }) => Err(format!("{server} has new files that only it has. Join it with its code again to look at them first.")),
            Ok(AddressJoin::Plain) => Err("Its Wisp didn't answer.".into()),
            Err(error) => Err(error),
        },
    })
}

fn joined_path(paths: &Paths) -> PathBuf {
    paths.data.join("servers").join("joined.json")
}

fn read_joined(paths: &Paths) -> HashMap<String, JoinedRecord> {
    std::fs::read(joined_path(paths)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn write_joined(paths: &Paths, records: &HashMap<String, JoinedRecord>) -> std::io::Result<()> {
    let path = joined_path(paths);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(records).map_err(std::io::Error::other)?)
}

#[tauri::command]
pub async fn join_friend_server(code: String, server_id: String, app: AppHandle) -> Result<String, String> {
    let progress = |step: &'static str, done_bytes: u64, total_bytes: u64, message: Option<String>| {
        let _ = app.emit(JOIN_EVENT, JoinProgress { code: code.clone(), server_id: server_id.clone(), step, done_bytes, total_bytes, message, report: None });
    };
    let host = social_name(&app, &code);
    let (outcome, trail) = connections::follow("friend", &format!("{host}'s server"), ReplyTo::Friend(code.clone()), join(&app, &code, &server_id, &progress)).await;
    match outcome {
        Ok(instance_id) => {
            progress("done", 0, 0, None);
            Ok(instance_id)
        }
        Err(error) => {
            failed(&app, &trail, JoinProgress { code: code.clone(), server_id: server_id.clone(), step: "failed", done_bytes: 0, total_bytes: 0, message: Some(error.clone()), report: None });
            Err(error)
        }
    }
}

async fn join(app: &AppHandle, code: &str, server_id: &str, progress: &(dyn Fn(&'static str, u64, u64, Option<String>) + Send + Sync)) -> Result<String, String> {
    let paths = app.state::<Paths>();
    let name = social_name(app, code);
    connections::joining_server(server_id);
    netlog(app, None, Level::Info, "join", &format!("Joining {name}'s server."));
    progress("asking", 0, 0, None);
    if social::relays_connected(app).await == 0 {
        netlog(app, None, Level::Problem, "relays", "No friends relay connected.");
        connections::why(Why::NoInternet);
        return Err("Wisp can't reach the friends relays right now. Check your internet connection and try again.".into());
    }
    let endpoint = Arc::new(Endpoint::open(OpenOptions::default()).await.map_err(|error| error.to_string())?);
    let player = paths.accounts().active().map(|account| Player { name: account.name, uuid: account.uuid });
    // A server that's starting answers "starting": ask again until it's up.
    let patience = tokio::time::Instant::now() + STARTING_PATIENCE;
    let answer = loop {
        let session = wisp_core::journal::new_id(now_ms());
        let request = Message::JoinRequest { server_id: server_id.to_string(), session: session.clone(), offer: endpoint.offer(), player: player.clone() };
        let answer = ask_friend(app, code, &session, &request).await;
        let answer = match answer {
            Ok(answer) => answer,
            Err(error) => {
                netlog(app, None, Level::Problem, "relays", &error);
                endpoint.close().await;
                return Err(error);
            }
        };
        if !answer.starting || tokio::time::Instant::now() >= patience {
            break answer;
        }
        netlog(app, None, Level::Info, "join", "The server is still starting; asking again in 5 s.");
        progress("waiting", 0, 0, None);
        tokio::time::sleep(Duration::from_secs(5)).await;
    };
    if let Some(error) = answer.error {
        netlog(app, None, Level::Problem, "join", &format!("Turned away: {error}"));
        connections::why(Why::turned_away(&error, player.as_ref().map_or("", |player| player.name.as_str())));
        endpoint.close().await;
        return Err(error);
    }
    let host = answer.offer.ok_or("They answered without a way to reach them.")?;
    netlog(app, None, Level::Info, "join", &format!("They let us in. Ways to reach them: {}.", describe_doors(&host.doors)));
    progress("connecting", 0, 0, None);
    endpoint.allow(&host.fingerprint);
    let started = std::time::Instant::now();
    let link = match endpoint.link_to(&host).await {
        Ok(link) => link,
        Err(error) => {
            for knock in endpoint.knocks() {
                netlog(app, None, Level::Warn, "door", &knock);
            }
            netlog(app, None, Level::Problem, "link", &format!("Couldn't connect after {} ms: {error}", started.elapsed().as_millis()));
            connections::why(Why::Unreachable { has_address: host.doors.iter().any(|door| !is_private_door(door)) });
            endpoint.close().await;
            return Err(unreachable_message(&error, &host));
        }
    };
    netlog(app, None, Level::Info, "link", &format!("Connected in {} ms ({}).", started.elapsed().as_millis(), link.describe()));
    let joined_host = JoinedHost { key: code.to_string(), name, address: lasting_address(&host.doors), way: Some(JoinWay::Friend { code: code.to_string(), server_id: server_id.to_string() }) };
    match set_up_and_play(app, &joined_host, &answer.server, &link, progress).await {
        Ok((instance_id, forwarding, skins)) => {
            netlog(app, None, Level::Info, "join", "Mods ready; the game is starting.");
            crate::server_chat::joined_friend(app, &instance_id, code, server_id);
            remember_join(app, instance_id.clone(), Joined { link, endpoint: Some(endpoint), forwarding, skins }).await;
            watch_joined_game(app.clone(), instance_id.clone());
            Ok(instance_id)
        }
        Err(error) => {
            netlog(app, None, Level::Problem, "join", &format!("Setting up failed: {error}"));
            connections::why(setup_why(&error));
            link.close();
            endpoint.close().await;
            Err(error)
        }
    }
}

/// How often an unanswered ask to join goes out again (the same wrap: they take it once).
const ASK_AGAIN_EVERY: Duration = Duration::from_secs(8);

/// Asks a friend's Wisp to let us in and waits for its answer, sending the same ask again every
/// few seconds (a relay that drops it, or a friend whose Wisp was reconnecting, still gets it).
async fn ask_friend(app: &AppHandle, code: &str, session: &str, request: &Message) -> Result<Answer, String> {
    let (answer_tx, mut answer_rx) = oneshot::channel();
    lock(&app.state::<Hosting>().asks).insert(session.to_string(), answer_tx);
    let forget = || {
        lock(&app.state::<Hosting>().asks).remove(session);
    };
    let wrapped = match social::wrap_for(app, code, request).await {
        Ok(wrapped) => wrapped,
        Err(error) => {
            forget();
            return Err(error);
        }
    };
    let deadline = tokio::time::Instant::now() + ANSWER_WITHIN;
    let mut delivered = false;
    loop {
        match social::publish(app, &wrapped).await {
            Ok(relays) => {
                if !delivered {
                    netlog(app, None, Level::Info, "relays", &format!("Ask taken by {relays} relay(s); waiting for the answer."));
                }
                delivered = true;
            }
            Err(error) => netlog(app, None, Level::Warn, "relays", &format!("Ask not sent: {error}")),
        }
        let wait = ASK_AGAIN_EVERY.min(deadline.saturating_duration_since(tokio::time::Instant::now()));
        match tokio::time::timeout(wait, &mut answer_rx).await {
            Ok(Ok(answer)) => {
                forget();
                return Ok(answer);
            }
            Ok(Err(_)) => {
                forget();
                return Err("The ask to join was dropped. Try again.".into());
            }
            Err(_) if tokio::time::Instant::now() >= deadline => {
                forget();
                return Err(if delivered {
                    let name = social::friend_name(app, code);
                    connections::why(Why::NoAnswer { host: name.clone() });
                    format!("{name} didn't answer. Their Wisp may be closed, have Friends turned off, or be offline.")
                } else {
                    connections::why(Why::NoInternet);
                    "Couldn't reach the friends relays to ask. Check your internet connection and try again.".to_string()
                });
            }
            Err(_) => {}
        }
    }
}

/// What to say when the link to a host couldn't form.
fn unreachable_message(error: &tunnel::TunnelError, host: &Offer) -> String {
    match error {
        tunnel::TunnelError::Unreachable if host.doors.iter().any(|door| !is_private_door(door)) => {
            "Couldn't reach their computer, directly or through their server's address. Their tunnel or router may be down: ask them to check the address on their server's page.".to_string()
        }
        tunnel::TunnelError::Unreachable => "Couldn't connect to their computer: both routers are strict. They can give the server an address anyone can reach (a playit tunnel) on its page, or you can play on the same network.".to_string(),
        other => format!("Couldn't connect to their computer: {other}"),
    }
}

/// A door on a home network (reachable only from the same one).
fn is_private_door(door: &str) -> bool {
    let host = door.rsplit_once(':').map_or(door, |(host, _)| host);
    host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_private() || ip.is_loopback() || ip.is_link_local())
}

/// Whose server is being joined: a friend (by friend code and name) or an address.
struct JoinedHost {
    /// What joins to the same server share (with its id): which instance plays it.
    key: String,
    /// For the instance's name: the friend's name, or the address.
    name: String,
    /// Its address for the game's server list; None when only Wisp can reach it.
    address: Option<String>,
    /// How to join it again without an address.
    way: Option<JoinWay>,
}

/// How joining by address went.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum AddressJoin {
    /// Not a Wisp server (or it didn't answer as one): play it as any server.
    Plain,
    /// On the way: the game starts into it.
    Joined { instance_id: String },
    /// It wants files only it has (not on Modrinth): asked first, since running them means
    /// trusting whoever runs the server.
    NeedsConsent { server: String, files: Vec<String> },
}

/// Joins a server hosted with Wisp by its address (one listed with Wisp's mark): matches its
/// mods and brings this player's skin, as joining a friend's does. Files only the server has wait
/// for `allow_host_files`.
#[tauri::command]
pub async fn join_server_address(address: String, allow_host_files: bool, app: AppHandle) -> Result<AddressJoin, String> {
    let progress = |step: &'static str, done_bytes: u64, total_bytes: u64, message: Option<String>| {
        let _ = app.emit(JOIN_EVENT, JoinProgress { code: address.clone(), server_id: String::new(), step, done_bytes, total_bytes, message, report: None });
    };
    let (outcome, trail) = connections::follow("address", &address, ReplyTo::Nobody, async {
        netlog(&app, None, Level::Info, "join", &format!("Joining {address}."));
        join_address(&app, &address, allow_host_files, &progress).await
    })
    .await;
    match &outcome {
        Ok(AddressJoin::Plain) => {
            netlog(&app, None, Level::Info, "join", &format!("{address} isn't a Wisp server (or its door didn't answer): joining it as any server."));
            progress("done", 0, 0, None);
        }
        Ok(_) => progress("done", 0, 0, None),
        Err(error) => failed(&app, &trail, JoinProgress { code: address.clone(), server_id: String::new(), step: "failed", done_bytes: 0, total_bytes: 0, message: Some(error.clone()), report: None }),
    }
    outcome
}

async fn join_address(app: &AppHandle, address: &str, allow_host_files: bool, progress: &(dyn Fn(&'static str, u64, u64, Option<String>) + Send + Sync)) -> Result<AddressJoin, String> {
    let host = JoinedHost { key: address.to_ascii_lowercase(), name: address.to_string(), address: Some(address.trim().to_string()), way: None };
    join_through_doors(app, &host, &[address.to_string()], allow_host_files, progress).await
}

/// Joins a Wisp server through the first of its addresses whose door answers (mods, skin and
/// all). Every door is knocked on at once, so a dead one doesn't hold up a live one. Plain when
/// none answers.
async fn join_through_doors(
    app: &AppHandle,
    host: &JoinedHost,
    addresses: &[String],
    allow_host_files: bool,
    progress: &(dyn Fn(&'static str, u64, u64, Option<String>) + Send + Sync),
) -> Result<AddressJoin, String> {
    let paths = app.state::<Paths>();
    let account = paths.accounts().active().ok_or("Add an account to play.")?;
    progress("asking", 0, 0, None);
    let ask = tunnel::Ask { name: account.name.clone(), uuid: account.uuid.replace('-', "").to_ascii_lowercase() };
    match knock(app, addresses, &ask).await {
        Knocked::Opened(link) => play_through(app, host, &None, link, None, allow_host_files, progress).await,
        Knocked::Refused => {
            connections::why(Why::NotWhitelisted { player: account.name.clone() });
            Err(format!("{} didn't let you in: it only takes players on its whitelist. Ask whoever runs it to add {}.", host.name, account.name))
        }
        Knocked::Nobody => Ok(AddressJoin::Plain),
    }
}

enum Knocked {
    Opened(Link),
    Refused,
    Nobody,
}

/// Knocks on up to six doors at once; the first to open wins (the rest are closed).
async fn knock(app: &AppHandle, addresses: &[String], ask: &tunnel::Ask) -> Knocked {
    let Ok(keys) = Keys::new() else {
        return Knocked::Nobody;
    };
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let mut knocks = Vec::new();
    for address in addresses.iter().take(6) {
        let (tx, keys, ask, address) = (tx.clone(), keys.clone(), ask.clone(), address.clone());
        knocks.push(tauri::async_runtime::spawn(async move {
            let started = std::time::Instant::now();
            let result = tunnel::ask_door(&address, &keys, &ask).await;
            let _ = tx.send((address, started.elapsed(), result)).await;
        }));
    }
    drop(tx);
    let mut refused = false;
    let mut opened = None;
    while let Some((address, took, result)) = rx.recv().await {
        match result {
            Ok((link, _)) => {
                netlog(app, None, Level::Info, "door", &format!("{address} answered as a Wisp server in {} ms.", took.as_millis()));
                if opened.is_none() {
                    opened = Some(link);
                    break;
                }
                link.close();
            }
            Err(tunnel::TunnelError::Refused) => {
                netlog(app, None, Level::Warn, "door", &format!("{address} turned us away (its whitelist)."));
                refused = true;
            }
            Err(error) => netlog(app, None, Level::Warn, "door", &format!("{address}: {error} (after {} ms).", took.as_millis())),
        }
    }
    for knock in knocks {
        knock.abort();
    }
    match opened {
        Some(link) => Knocked::Opened(link),
        None if refused => Knocked::Refused,
        None => Knocked::Nobody,
    }
}

/// Once a link to a Wisp server is open: asks first about files only it has, then sets up the
/// instance and starts the game into it.
async fn play_through(
    app: &AppHandle,
    host: &JoinedHost,
    card: &Option<ServerCard>,
    link: Link,
    endpoint: Option<Arc<Endpoint>>,
    allow_host_files: bool,
    progress: &(dyn Fn(&'static str, u64, u64, Option<String>) + Send + Sync),
) -> Result<AddressJoin, String> {
    let close = |link: &Link, endpoint: Option<Arc<Endpoint>>| {
        link.close();
        if let Some(endpoint) = endpoint {
            tauri::async_runtime::spawn(async move { endpoint.close().await });
        }
    };
    if !allow_host_files {
        let manifest = match ready_manifest(&link, progress).await {
            Ok(manifest) => manifest,
            Err(error) => {
                close(&link, endpoint);
                return Err(error);
            }
        };
        let Ok(pack) = serde_json::from_slice::<Pack>(&manifest) else {
            close(&link, endpoint);
            return Err("The server sent a list this Wisp can't read. Update Wisp.".to_string());
        };
        let pack = pack.cleaned();
        // Files it was already let to install (the very same ones) don't need asking about again.
        let had = read_joined(&app.state::<Paths>()).remove(&format!("{}/{}", host.key, pack.server_id)).unwrap_or_default().files;
        let host_only: Vec<String> = pack.files.iter().filter(|file| file.url.is_none() && had.get(&file.path) != Some(&file.sha1)).map(|file| file.path.trim_start_matches("mods/").to_string()).collect();
        if !host_only.is_empty() {
            close(&link, endpoint);
            return Ok(AddressJoin::NeedsConsent { server: pack.name, files: host_only });
        }
    }
    progress("connecting", 0, 0, None);
    match set_up_and_play(app, host, card, &link, progress).await {
        Ok((instance_id, forwarding, skins)) => {
            netlog(app, None, Level::Info, "join", "Mods ready; the game is starting.");
            crate::server_chat::joined_address(app, &instance_id, &host.key, &host.name);
            remember_join(app, instance_id.clone(), Joined { link, endpoint, forwarding, skins }).await;
            watch_joined_game(app.clone(), instance_id.clone());
            Ok(AddressJoin::Joined { instance_id })
        }
        Err(error) => {
            netlog(app, None, Level::Problem, "join", &format!("Setting up failed: {error}"));
            connections::why(setup_why(&error));
            close(&link, endpoint);
            Err(error)
        }
    }
}

// ── Join codes ──

fn relays() -> Vec<String> {
    wisp_core::social::settled_relays(&[])
}

/// Where a server keeps the key its code comes from.
const CODE_FILE: &str = ".wisp-code";

/// A server's join code (its key is made the first time it's asked for).
fn code_of(dir: &std::path::Path) -> Option<String> {
    wisp_core::codes::ServerCode::load_or_make(&dir.join(CODE_FILE)).ok().map(|code| code.code())
}

/// What a server's code says about it right now.
/// What a server's code says about it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CodeSays {
    Starting,
    Up,
    Stopped,
}

/// What the code should say now, from the server's state.
fn code_says_now(app: &AppHandle, id: &str) -> CodeSays {
    match process_of(app, id).map(|process| process.state()) {
        Some(RunState::Running) => CodeSays::Up,
        Some(RunState::Starting) => CodeSays::Starting,
        _ => CodeSays::Stopped,
    }
}

fn code_card(app: &AppHandle, server: &HostedServer, says: CodeSays) -> wisp_core::codes::CodeCard {
    let dir = store(&app.state::<Paths>()).root().join(&server.id);
    let properties = Properties::read(&dir);
    let process = process_of(app, &server.id);
    wisp_core::codes::CodeCard {
        name: server.name.clone(),
        game_version: server.game_version.clone(),
        loader: server.loader.as_str().to_string(),
        software: server.software.map(|software| software.as_str().to_string()),
        addresses: doors_of(app, server),
        online: says == CodeSays::Up,
        starting: says == CodeSays::Starting,
        players: process.as_ref().map_or(0, |process| process.players().len() as u32),
        max_players: properties.get("max-players").and_then(|value| value.trim().parse().ok()).unwrap_or(20),
        mods: core_hosting::mod_count(&dir) as u32,
        skin_key: skin_key_of(app, &server.id),
        phones: phones::address(app, server),
        at: now_ms(),
    }
}

/// Says where the server is now, for whoever has its code (in the background). If no relay takes
/// it, tries again a few times (otherwise a stale word could stand until the next one, half an
/// hour away), unless something newer has been said by then.
fn announce_code(app: &AppHandle, id: &str, says: CodeSays) {
    let app = app.clone();
    let id = id.to_string();
    let turn = {
        let hosting = app.state::<Hosting>();
        let mut said = lock(&hosting.code_said);
        let turn = said.get(&id).copied().unwrap_or(0) + 1;
        said.insert(id.clone(), turn);
        turn
    };
    tauri::async_runtime::spawn(async move {
        for wait in [0, 5, 20, 60] {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            if lock(&app.state::<Hosting>().code_said).get(&id) != Some(&turn) {
                return;
            }
            let store = store(&app.state::<Paths>());
            let (Some(server), Some(dir)) = (store.get(&id), store.dir_of(&id)) else {
                return;
            };
            let Ok(code) = wisp_core::codes::ServerCode::load_or_make(&dir.join(CODE_FILE)) else {
                return;
            };
            let card = code_card(&app, &server, says);
            if code.publish(&card, &relays()).await.is_ok() {
                return;
            }
        }
    });
}

/// Keeps a running server's word fresh on the relays (its players, and in case one forgot).
async fn keep_announcing(app: AppHandle, id: String) {
    loop {
        announce_code(&app, &id, CodeSays::Up);
        tokio::time::sleep(Duration::from_secs(30 * 60)).await;
    }
}

/// What a code leads to.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeLookup {
    /// The code, tidied up.
    code: String,
    /// The server, as it last said; none when no relay has heard of it.
    server: Option<wisp_core::codes::CodeCard>,
}

/// Finds the server a join code belongs to.
#[tauri::command]
pub async fn look_up_server_code(code: String) -> Result<CodeLookup, String> {
    let code = wisp_core::codes::normalize(&code).ok_or("That isn't a Wisp code. They look like WISP-7K2M-9QXA-4F2P.")?;
    let server = wisp_core::codes::resolve(&code, &relays()).await.map_err(|error| format!("Couldn't look it up: {error}"))?;
    Ok(CodeLookup { code, server })
}

/// Joins a server by its code: wherever it can be reached now, mods and skin and all. Its
/// addresses are tried first; when none answers (no tunnel, a strict router), the two Wisps meet
/// over the relays and connect directly, as friends' do.
#[tauri::command]
pub async fn join_server_code(code: String, allow_host_files: bool, app: AppHandle) -> Result<AddressJoin, String> {
    let code = wisp_core::codes::normalize(&code).ok_or("That isn't a Wisp code. They look like WISP-7K2M-9QXA-4F2P.")?;
    let progress = |step: &'static str, done_bytes: u64, total_bytes: u64, message: Option<String>| {
        let _ = app.emit(JOIN_EVENT, JoinProgress { code: code.clone(), server_id: String::new(), step, done_bytes, total_bytes, message, report: None });
    };
    progress("asking", 0, 0, None);
    let (outcome, trail) = connections::follow("code", &code, ReplyTo::Code(code.clone()), async {
        netlog(&app, None, Level::Info, "join", &format!("Joining {code}."));
        join_code(&app, &code, allow_host_files, &progress).await
    })
    .await;
    match &outcome {
        Ok(_) => progress("done", 0, 0, None),
        Err(error) => failed(&app, &trail, JoinProgress { code: code.clone(), server_id: String::new(), step: "failed", done_bytes: 0, total_bytes: 0, message: Some(error.clone()), report: None }),
    }
    outcome
}

async fn join_code(app: &AppHandle, code: &str, allow_host_files: bool, progress: &(dyn Fn(&'static str, u64, u64, Option<String>) + Send + Sync)) -> Result<AddressJoin, String> {
    let found = wisp_core::codes::find(code, &relays()).await.map_err(|error| {
        connections::why(Why::NoInternet);
        format!("Couldn't look the code up: {error}")
    })?;
    let Some(mut found) = found else {
        connections::why(Why::NoCode { code: code.to_string() });
        return Err(format!("No server has {code}. Check it, or ask whoever runs it to start the server."));
    };
    netlog(
        app,
        None,
        Level::Info,
        "join",
        &format!("Found {}: {}; addresses: {}.", found.card.name, if found.card.online { "running" } else if found.card.starting { "starting" } else { "stopped" }, describe_doors(&found.card.addresses)),
    );
    if let Some(key) = &found.card.skin_key {
        crate::trust_skin_key(app, key);
    }
    // On its way up: wait for it to say it's up.
    if found.card.starting && !found.card.online {
        progress("waiting", 0, 0, None);
        found.card = wait_while_starting(code, found.card).await;
    }
    let server = &found.card;
    if server.starting && !server.online {
        connections::why(Why::StillStarting { server: server.name.clone() });
        return Err(format!("{} is taking a long time to start. Try again in a minute.", server.name));
    }
    if !server.online {
        connections::why(Why::NotRunning { server: server.name.clone() });
        return Err(format!("{} isn't running right now.", server.name));
    }
    // Joins by code share an instance per code, wherever the server moves.
    let host = JoinedHost { key: code.to_string(), name: server.name.clone(), address: lasting_address(&server.addresses), way: Some(JoinWay::Code { code: code.to_string() }) };
    match join_through_doors(app, &host, &server.addresses, allow_host_files, progress).await? {
        AddressJoin::Plain => {}
        other => return Ok(other),
    }
    netlog(app, None, Level::Info, "join", "No address answered as a Wisp server; asking its Wisp over the relays instead.");
    join_by_signal(app, &host, &found.key, allow_host_files, progress).await
}

/// Asks the server's Wisp over the relays (to its code's key, from a key made for this join) and
/// connects to it directly.
async fn join_by_signal(app: &AppHandle, host: &JoinedHost, server: &wisp_core::social::PublicKey, allow_host_files: bool, progress: &(dyn Fn(&'static str, u64, u64, Option<String>) + Send + Sync)) -> Result<AddressJoin, String> {
    let account = app.state::<Paths>().accounts().active().ok_or("Add an account to play.")?;
    let player = Player { name: account.name.clone(), uuid: account.uuid.clone() };
    let endpoint = Arc::new(Endpoint::open(OpenOptions::default()).await.map_err(|error| error.to_string())?);
    let asking = match wisp_core::codes::Asking::open(&relays()).await {
        Ok(asking) => asking,
        Err(error) => {
            endpoint.close().await;
            connections::why(Why::NoInternet);
            return Err(format!("Couldn't reach {}: its address isn't answering, and the relays couldn't be reached ({error}).", host.name));
        }
    };
    let patience = tokio::time::Instant::now() + STARTING_PATIENCE;
    let answer = loop {
        let session = wisp_core::journal::new_id(now_ms());
        let request = Message::JoinRequest { server_id: String::new(), session: session.clone(), offer: endpoint.offer(), player: Some(player.clone()) };
        let answer = ask_server(app, &asking, server, &session, &request).await;
        match answer {
            Some(Message::JoinAnswer { starting: true, .. }) if tokio::time::Instant::now() < patience => {
                progress("waiting", 0, 0, None);
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            other => break other,
        }
    };
    asking.close().await;
    let (offer, card) = match answer {
        Some(Message::JoinAnswer { error: Some(error), .. }) => {
            netlog(app, None, Level::Problem, "join", &format!("Turned away: {error}"));
            connections::why(Why::turned_away(&error, &player.name));
            endpoint.close().await;
            return Err(error);
        }
        Some(Message::JoinAnswer { offer: Some(offer), server, .. }) => (offer, server),
        _ => {
            endpoint.close().await;
            connections::why(Why::NoAnswer { host: host.name.clone() });
            return Err(format!("Couldn't reach {}: its address isn't answering, and its Wisp didn't answer over the relays. Ask whoever runs it to check the server's page.", host.name));
        }
    };
    if let Some(card) = &card {
        connections::joining_server(&card.id);
    }
    netlog(app, None, Level::Info, "join", &format!("Its Wisp let us in over the relays. Ways to reach it: {}.", describe_doors(&offer.doors)));
    progress("connecting", 0, 0, None);
    endpoint.allow(&offer.fingerprint);
    let started = std::time::Instant::now();
    let link = match endpoint.link_to(&offer).await {
        Ok(link) => link,
        Err(error) => {
            for knock in endpoint.knocks() {
                netlog(app, None, Level::Warn, "door", &knock);
            }
            netlog(app, None, Level::Problem, "link", &format!("Couldn't connect after {} ms: {error}", started.elapsed().as_millis()));
            connections::why(Why::Unreachable { has_address: offer.doors.iter().any(|door| !is_private_door(door)) });
            endpoint.close().await;
            return Err(unreachable_message(&error, &offer));
        }
    };
    netlog(app, None, Level::Info, "link", &format!("Connected in {} ms ({}).", started.elapsed().as_millis(), link.describe()));
    play_through(app, host, &card, link, Some(endpoint), allow_host_files, progress).await
}

/// Sends an ask to a server's code key, again every few seconds, until its answer for `session`.
async fn ask_server(app: &AppHandle, asking: &wisp_core::codes::Asking, server: &wisp_core::social::PublicKey, session: &str, request: &Message) -> Option<Message> {
    let event = match asking.send(server, request).await {
        Ok(event) => event,
        Err(error) => {
            netlog(app, None, Level::Warn, "relays", &format!("Ask not sent: {error}"));
            return None;
        }
    };
    let deadline = tokio::time::Instant::now() + ANSWER_WITHIN;
    while tokio::time::Instant::now() < deadline {
        let wait = ASK_AGAIN_EVERY.min(deadline.saturating_duration_since(tokio::time::Instant::now()));
        let waited_until = tokio::time::Instant::now() + wait;
        while let Some(message) = asking.next_from(server, waited_until.saturating_duration_since(tokio::time::Instant::now())).await {
            if matches!(&message, Message::JoinAnswer { session: answered, .. } if answered == session) {
                return Some(message);
            }
        }
        let _ = asking.resend(&event).await;
    }
    None
}

/// The host's side of joining by code: listens for asks to the server's code key while it runs,
/// and answers each one the server would let in with the way to reach this computer.
async fn listen_for_code_joins(app: AppHandle, id: String) {
    use wisp_core::social::StreamExt as _;
    let Some(dir) = store(&app.state::<Paths>()).dir_of(&id) else {
        return;
    };
    let Ok(code) = wisp_core::codes::ServerCode::load_or_make(&dir.join(CODE_FILE)) else {
        return;
    };
    let relays = relays();
    // Relays come and go: listen again after a quiet failure.
    loop {
        let Ok((client, mut notifications)) = wisp_core::codes::listen(code.keys(), &relays).await else {
            tokio::time::sleep(Duration::from_secs(30)).await;
            continue;
        };
        let mut answered = HashSet::new();
        while let Some(notification) = notifications.next().await {
            let wisp_core::social::ClientNotification::Event { event, .. } = notification else {
                if matches!(notification, wisp_core::social::ClientNotification::Shutdown) {
                    break;
                }
                continue;
            };
            let Some(received) = wisp_core::social::unwrap(code.keys(), &event) else {
                continue;
            };
            // A player who couldn't join with the code sent what went wrong (the code's key is
            // this server's own, so it's about this server).
            if let Message::JoinReport { mut report, .. } = received.message {
                report.server_id = Some(id.clone());
                let from = report.player.clone();
                connections::received(&app, &from, Some(id.clone()), report);
                continue;
            }
            let Message::JoinRequest { session, offer, player, .. } = received.message else {
                continue;
            };
            if now_ms() - received.at.min(now_ms()) > wisp_core::social::JOIN_FRESH_MS || !answered.insert(session.clone()) {
                continue;
            }
            let (app, id, client, relays, keys, asker) = (app.clone(), id.clone(), client.clone(), relays.clone(), code.keys().clone(), received.from);
            tauri::async_runtime::spawn(async move {
                let answer = answer_code_join(&app, &id, &session, &offer, player.as_ref()).await;
                if let Ok(event) = wisp_core::social::wrap(&keys, &asker, &answer) {
                    let _ = wisp_core::social::publish_on(&client, &relays, &event).await;
                }
            });
        }
        client.shutdown().await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn answer_code_join(app: &AppHandle, id: &str, session: &str, offer: &Offer, player: Option<&Player>) -> Message {
    let refuse = |error: String| Message::JoinAnswer { session: session.to_string(), offer: None, server: None, error: Some(error), starting: false };
    let Some(server) = store(&app.state::<Paths>()).get(id) else {
        return refuse("That server isn't there anymore.".into());
    };
    if !up_within(app, id, STARTING_WAIT).await {
        return Message::JoinAnswer { session: session.to_string(), offer: None, server: None, error: Some(format!("{} is still starting. Try again in a minute.", server.name)), starting: true };
    }
    if process_of(app, id).is_none_or(|process| process.state() != RunState::Running) {
        return refuse(format!("{} isn't running right now.", server.name));
    }
    let Some(player) = player else {
        return refuse("Update Wisp to join this server.".into());
    };
    if let Err(error) = admits(app, id, &player.name, &player.uuid) {
        netlog(app, Some(id), Level::Warn, "join", &format!("Turned {} away (joining with the code): {error}", player.name));
        return refuse(error);
    }
    match open_link_to(app, &server, offer, Some(player)).await {
        Ok(answer) => {
            netlog(app, Some(id), Level::Info, "join", &format!("Let {} in (joining with the code). Ways to reach this computer sent: {}.", player.name, describe_doors(&answer.doors)));
            emit(app, id, Change::Changed);
            Message::JoinAnswer { session: session.to_string(), offer: Some(answer), server: Some(card(app, &server)), error: None, starting: false }
        }
        Err(error) => refuse(error),
    }
}

/// The host's mod list. A host whose server is still starting (or just up and still listing its
/// mods) sends an empty one: wait and ask again, rather than calling it unreadable.
async fn ready_manifest(link: &Link, progress: &(dyn Fn(&'static str, u64, u64, Option<String>) + Send + Sync)) -> Result<Vec<u8>, String> {
    let patience = tokio::time::Instant::now() + STARTING_PATIENCE;
    loop {
        let manifest = link.manifest().await.map_err(|error| error.to_string())?;
        if !manifest.is_empty() {
            return Ok(manifest);
        }
        if tokio::time::Instant::now() >= patience {
            return Err("The server is taking a long time to start. Try again in a minute.".into());
        }
        progress("waiting", 0, 0, None);
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

/// Asks the relays again every few seconds until a starting server says it's up (or gives up).
async fn wait_while_starting(code: &str, mut server: wisp_core::codes::CodeCard) -> wisp_core::codes::CodeCard {
    let patience = tokio::time::Instant::now() + STARTING_PATIENCE;
    while server.starting && !server.online && tokio::time::Instant::now() < patience {
        tokio::time::sleep(Duration::from_secs(5)).await;
        if let Ok(Some(newer)) = wisp_core::codes::resolve(code, &relays()).await
            && newer.at >= server.at
        {
            server = newer;
        }
    }
    server
}

/// Makes or updates the instance that matches the host's, fetches what it's missing, and starts
/// the game straight into the server through the link.
#[allow(clippy::type_complexity)]
async fn set_up_and_play(
    app: &AppHandle,
    host: &JoinedHost,
    card: &Option<ServerCard>,
    link: &Link,
    progress: &(dyn Fn(&'static str, u64, u64, Option<String>) + Send + Sync),
) -> Result<(String, tokio::task::JoinHandle<()>, Option<tokio::task::JoinHandle<()>>), String> {
    let paths = app.state::<Paths>();
    let network = app.state::<Network>();
    progress("mods", 0, 0, None);
    let manifest = ready_manifest(link, progress).await?;
    let pack: Pack = serde_json::from_slice::<Pack>(&manifest).map_err(|_| "Their Wisp sent a list this one can't read. Update both to the newest Wisp.".to_string())?.cleaned();
    let loader: Loader = serde_json::from_value(serde_json::Value::String(pack.loader.clone())).map_err(|_| format!("Their server runs {}, which this Wisp doesn't know.", pack.loader))?;
    let host_name = host.name.clone();
    let key = format!("{}/{}", host.key, pack.server_id);
    let instances = paths.instances();
    let mut records = read_joined(&paths);
    // Joined before as a friend's or by its code, and now by the address that put in the list: the
    // same server, so the same instance.
    let key = match &host.address {
        Some(address) if host.way.is_none() && !records.contains_key(&key) => {
            let (address, ending) = (wisp_core::servers::address_key(address), format!("/{}", pack.server_id));
            records.iter().find(|(known, record)| known.ends_with(&ending) && !record.address.is_empty() && wisp_core::servers::address_key(&record.address) == address).map_or(key, |(known, _)| known.clone())
        }
        _ => key,
    };
    let record = records.remove(&key).unwrap_or_default();
    let instance = match instances.get(&record.instance_id) {
        Some(instance) => {
            if crate::library::busy(&app.state::<Launches>(), &instance.id) {
                return Err(format!("{} is already running.", instance.name));
            }
            if instance.game_version != pack.game_version || instance.loader != loader || instance.loader_version != pack.loader_version {
                instances
                    .update(&instance.id, |instance| {
                        instance.game_version = pack.game_version.clone();
                        instance.loader = loader;
                        instance.loader_version = pack.loader_version.clone();
                    })
                    .map_err(|error| error.to_string())?
            } else {
                instance
            }
        }
        None => instances
            .create(
                NewInstance { name: format!("{} ({host_name})", card.as_ref().map_or(pack.name.as_str(), |card| card.name.as_str())), game_version: pack.game_version.clone(), loader, loader_version: pack.loader_version.clone(), icon: Some("wisp:7".into()) },
                pack.loader_version.clone(),
                now_ms(),
            )
            .map_err(|error| error.to_string())?,
    };
    let instance_dir = instances.dir_of(&instance.id).ok_or("The instance went missing.")?;
    let game_dir = instance_dir.join(GAME_DIR);

    // What's missing comes from Modrinth where it can, else from the host over the link.
    let plan = {
        let (pack, game_dir, installed) = (pack.clone(), game_dir.clone(), record.files.clone());
        blocking(move || Ok(pack::plan(&pack, &game_dir, &installed))).await?
    };
    for path in &plan.remove {
        let _ = std::fs::remove_file(game_dir.join(path));
    }
    let total: u64 = plan.get.iter().map(|file| file.size).sum();
    let downloads: Vec<Download> = plan
        .get
        .iter()
        .filter_map(|file| Some(Download { url: file.url.clone()?, path: game_dir.join(&file.path), sha1: Some(file.sha1.clone()), size: Some(file.size), executable: false }))
        .collect();
    let counter = Arc::new(Progress::default());
    if !downloads.is_empty() {
        let concurrency = crate::current_settings(&app.state::<SettingsState>()).concurrent_downloads as usize;
        let downloading = launch::download_all(&network.downloads, downloads, concurrency, &counter);
        tokio::pin!(downloading);
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        loop {
            tokio::select! {
                _ = &mut downloading => break,
                _ = tick.tick() => progress("mods", counter.done_bytes.load(Ordering::Relaxed), total, None),
            }
        }
    }
    // Over the link: files no site has, and any download that didn't work.
    let mut fetched = counter.done_bytes.load(Ordering::Relaxed);
    for file in &plan.get {
        let target = game_dir.join(&file.path);
        let present = pack::hash_file(&target).is_some_and(|(sha1, _)| sha1 == file.sha1);
        if present {
            continue;
        }
        link.fetch(&file.sha1, &target).await.map_err(|error| format!("Couldn't get {} from them: {error}", file.path.trim_start_matches("mods/")))?;
        fetched += file.size;
        progress("mods", fetched.min(total), total, None);
    }
    let files: HashMap<String, String> = pack.files.iter().map(|file| (file.path.clone(), file.sha1.clone())).collect();
    let _ = wisp_core::inventory::record_pack_files(&instance_dir, &files);
    records.insert(key.clone(), JoinedRecord { instance_id: instance.id.clone(), files, ..record.clone() });
    let _ = write_joined(&paths, &records);

    progress("launching", total, total, None);
    // Where players sign in through the host's skin server: hand it this player and skin, and
    // point the game at it through the link.
    let skins = match pack.skin_port {
        Some(host_port) if signs_in_through_wisp() => Some(host_skins(app, link, host_port, &instance.id).await?),
        _ => None,
    };
    // At the port the game's list has it at, when that's how it's reached.
    let before = Some(record.address.as_str()).filter(|address| !address.is_empty());
    let port = before.filter(|address| wisp_core::servers::is_here(address)).and_then(|address| ServerAddress::parse(address).ok()?.port);
    let (port, forwarding) = link.forward(port).await.map_err(|error| error.to_string())?;
    // In the game's server list (and so on Wisp's Servers page) from now on.
    let name = card.as_ref().map_or(pack.name.as_str(), |card| card.name.as_str());
    let address = host.address.clone().unwrap_or_else(|| format!("127.0.0.1:{port}"));
    keep_in_list(app, &game_dir, name, &address, before, host.address.is_none());
    if let Some(kept) = records.get_mut(&key) {
        kept.address = address;
        kept.way = host.way.clone().or_else(|| record.way.clone());
        kept.joined_at = now_ms();
        let _ = write_joined(&paths, &records);
    }
    if let Err(error) = launch(app, &instance.id, format!("127.0.0.1:{port}")).await {
        forwarding.abort();
        if let Some(skins) = skins {
            skins.abort();
        }
        lock(&app.state::<crate::SkinServerState>().2).remove(&instance.id);
        return Err(error);
    }
    Ok((instance.id, forwarding, skins))
}

/// Puts a server in an instance's server list, the one the game shows (and Wisp's Servers page),
/// unless it's there already. `only_wisp` is for one with no address of its own: its name says so,
/// since the game alone can't reach it. Not being able to never stops anyone playing.
fn keep_in_list(app: &AppHandle, game_dir: &std::path::Path, name: &str, address: &str, was: Option<&str>, only_wisp: bool) {
    let mut name: String = wisp_core::servers::strip_codes(name).chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string();
    if name.is_empty() {
        name = "Minecraft server".to_string();
    }
    if only_wisp {
        name.push_str(wisp_core::servers::FROM_WISP);
    }
    match wisp_core::servers::keep(game_dir, &name, address, was) {
        Ok(true) => netlog(app, None, Level::Info, "list", &format!("{name} is in the game's server list as {address}.")),
        Ok(false) => {}
        Err(error) => netlog(app, None, Level::Warn, "list", &format!("Couldn't put {name} in the game's server list: {error}")),
    }
}

/// Hands the host who this computer plays as and its skin, opens the way to the host's skin
/// server, and has the next launch of `instance_id` sign in through it.
async fn host_skins(app: &AppHandle, link: &Link, host_port: u16, instance_id: &str) -> Result<tokio::task::JoinHandle<()>, String> {
    use base64::Engine;
    let paths = app.state::<Paths>();
    let account = paths.accounts().active().ok_or("Add an account to play.")?;
    let worn = crate::worn_skin(&paths.data);
    let upload = Upload {
        name: account.name.clone(),
        uuid: account.uuid.replace('-', "").to_ascii_lowercase(),
        slim: worn.as_ref().is_some_and(|skin| skin.slim),
        png: worn.map(|skin| base64::engine::general_purpose::STANDARD.encode(skin.png)),
    };
    link.hand_in(&upload).await.map_err(|error| error.to_string())?;
    let (port, task) = link.forward_skins(host_port).await.map_err(|error| error.to_string())?;
    // The host's skin server describes itself (the key its skin data is signed with) through the link.
    let fetched = async {
        let response = app.state::<Network>().client.get(format!("http://127.0.0.1:{port}/")).send().await.ok()?;
        response.error_for_status().ok()?.text().await.ok()
    };
    let Some(metadata) = tokio::time::timeout(Duration::from_secs(10), fetched).await.ok().flatten() else {
        task.abort();
        return Err("Their Wisp's skin service didn't answer.".into());
    };
    let host = wisp_core::skin_server::SkinServer { api_root: format!("http://127.0.0.1:{port}/"), metadata, port, public_key: String::new() };
    lock(&app.state::<crate::SkinServerState>().2).insert(instance_id.to_string(), host);
    Ok(task)
}

fn social_name(app: &AppHandle, code: &str) -> String {
    social::friend_name(app, code)
}

/// Closes the link to a friend's server once the game that joined it closes.
fn watch_joined_game(app: AppHandle, instance_id: String) {
    tauri::async_runtime::spawn(async move {
        let playing = |app: &AppHandle| crate::library::busy(&app.state::<Launches>(), &instance_id);
        // It takes a moment to show up as running.
        for _ in 0..20 {
            if playing(&app) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        while playing(&app) {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        let ended = lock(&app.state::<Hosting>().joined).remove(&instance_id);
        lock(&app.state::<crate::SkinServerState>().2).remove(&instance_id);
        if let Some(ended) = ended {
            ended.forwarding.abort();
            if let Some(skins) = ended.skins {
                skins.abort();
            }
            ended.link.close();
            if let Some(endpoint) = ended.endpoint {
                endpoint.close().await;
            }
        }
    });
}

// ── Skins when joining from Minecraft's own server list ──

/// The game connected to `address` from inside Minecraft (its server list, or by address). When
/// that's somebody's server hosted with Wisp, this hands its host the player and their skin over
/// Wisp's link, and opens the way to its skin server here. The host waits a few seconds for that
/// before letting the player in, so they arrive with their skin, and (with the skin key testers
/// share) everyone sees everyone's.
pub fn bring_skin(app: &AppHandle, instance_id: &str, address: String) {
    if !signs_in_through_wisp() {
        return;
    }
    let (app, instance_id) = (app.clone(), instance_id.to_string());
    tauri::async_runtime::spawn(async move {
        let _ = bring(&app, &instance_id, &address).await;
    });
}

async fn bring(app: &AppHandle, instance_id: &str, address: &str) -> Result<(), String> {
    // A server hosted here: this computer's own skin server answers for it already.
    if hosted_here(app, address).is_some() {
        return Ok(());
    }
    // Met as the game started: the host has this player's skin, and its skin server is here.
    let key = door_key(address);
    if lock(&app.state::<Hosting>().ahead).get(instance_id).is_some_and(|met| met.contains_key(&key)) {
        return Ok(());
    }
    // Only Wisp's doors (their server list answer carries its mark): nobody else's server is
    // knocked on.
    let status = wisp_core::servers::status(address).await;
    if !status.online || !status.wisp {
        return Ok(());
    }
    if let Some(key) = &status.wisp_skin_key {
        crate::trust_skin_key(app, key);
    }
    // Whatever this game had open for the server before (it left, or is joining again) goes
    // first, so its skin server's port here is free again.
    if let Some(previous) = lock(&app.state::<Hosting>().joined).remove(instance_id) {
        previous.forwarding.abort();
        if let Some(skins) = previous.skins {
            skins.abort();
        }
        previous.link.close();
    }
    let Some(ahead) = meet_door(app, address).await? else {
        return Ok(());
    };
    netlog(app, None, Level::Info, "skins", &format!("{}: skin handed in as the game connected.", short(address)));
    remember_join(app, instance_id.to_string(), Joined { link: ahead.link, endpoint: None, forwarding: ahead.forwarding, skins: None }).await;
    watch_joined_game(app.clone(), instance_id.to_string());
    Ok(())
}

/// Knocks on a Wisp server's door as this player, hands in who they are and their skin, and opens
/// the way to its skin server here (on the port its skin addresses name). None when the server
/// has no skin server (builds where players sign in with Microsoft).
async fn meet_door(app: &AppHandle, address: &str) -> Result<Option<Ahead>, String> {
    let paths = app.state::<Paths>();
    let account = paths.accounts().active().ok_or("No account")?;
    let keys = Keys::new().map_err(|error| error.to_string())?;
    let ask = tunnel::Ask { name: account.name.clone(), uuid: account.uuid.replace('-', "").to_ascii_lowercase() };
    let (link, _) = tunnel::ask_door(address, &keys, &ask).await.map_err(|error| error.to_string())?;
    use base64::Engine;
    let worn = crate::worn_skin(&paths.data);
    let upload = Upload {
        name: account.name.clone(),
        uuid: ask.uuid.clone(),
        slim: worn.as_ref().is_some_and(|skin| skin.slim),
        png: worn.map(|skin| base64::engine::general_purpose::STANDARD.encode(skin.png)),
    };
    // The skin first (the host's login waits for it), the list beside it: through a tunnel each
    // is a connection of its own, and every round trip counts.
    let (handed, manifest) = tokio::join!(link.hand_in(&upload), link.manifest());
    if let Err(error) = handed {
        link.close();
        return Err(error.to_string());
    }
    let manifest = match manifest {
        Ok(manifest) => manifest,
        Err(error) => {
            link.close();
            return Err(error.to_string());
        }
    };
    let Some(host_port) = serde_json::from_slice::<Pack>(&manifest).ok().and_then(|pack| pack.skin_port) else {
        link.close();
        return Ok(None);
    };
    // Skin addresses in the host's answers name its own port on 127.0.0.1: the same port here
    // leads to it, through the link.
    match link.forward_skins(host_port).await {
        Ok((_, forwarding)) => Ok(Some(Ahead { link, forwarding })),
        Err(error) => {
            link.close();
            Err(error.to_string())
        }
    }
}

/// An address as the game's list and its "Connecting to" line may each write it.
fn door_key(address: &str) -> String {
    let address = address.trim().to_ascii_lowercase();
    address.strip_suffix(&format!(":{}", core_hosting::DEFAULT_PORT)).map(str::to_string).unwrap_or(address)
}

/// Before a game starts: meets every Wisp server in its own list (`doors`, already pinged), so
/// whichever the player joins, the host has their skin before the login asks for it, and the
/// other players' skins come through from the first moment. Closed when the game closes.
pub fn bring_skins_ahead(app: &AppHandle, instance_id: &str, doors: Vec<String>) {
    if !signs_in_through_wisp() || doors.is_empty() {
        return;
    }
    let (app, instance_id) = (app.clone(), instance_id.to_string());
    tauri::async_runtime::spawn(async move {
        let doors: Vec<String> = doors.into_iter().filter(|address| hosted_here(&app, address).is_none()).take(6).collect();
        let meetings: Vec<_> = doors
            .into_iter()
            .map(|address| {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let met = tokio::time::timeout(Duration::from_secs(20), meet_door(&app, &address)).await;
                    (address, met)
                })
            })
            .collect();
        let mut kept = HashMap::new();
        for meeting in meetings {
            let Ok((address, met)) = meeting.await else {
                continue;
            };
            match met {
                Ok(Ok(Some(ahead))) => {
                    netlog(&app, None, Level::Info, "skins", &format!("{}: skin handed in before the game started.", short(&address)));
                    kept.insert(door_key(&address), ahead);
                }
                Ok(Ok(None)) => {}
                Ok(Err(error)) => netlog(&app, None, Level::Warn, "skins", &format!("{}: couldn't hand in the skin ahead: {error}", short(&address))),
                Err(_) => netlog(&app, None, Level::Warn, "skins", &format!("{}: the server's door didn't answer in 20 s, so the skin goes in as the game connects.", short(&address))),
            }
        }
        if kept.is_empty() {
            return;
        }
        let previous = lock(&app.state::<Hosting>().ahead).insert(instance_id.clone(), kept);
        for (_, ahead) in previous.into_iter().flatten() {
            ahead.close();
        }
        // Kept while the game is getting ready and playing; closed after.
        let playing = |app: &AppHandle| crate::library::busy(&app.state::<Launches>(), &instance_id);
        while playing(&app) {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        let ended = lock(&app.state::<Hosting>().ahead).remove(&instance_id);
        for (_, ahead) in ended.into_iter().flatten() {
            ahead.close();
        }
    });
}

/// Which of the servers running here `address` is, if any (playing on your own server).
pub(crate) fn hosted_here(app: &AppHandle, address: &str) -> Option<String> {
    let wanted = address.trim().to_ascii_lowercase();
    let ids: Vec<String> = lock(&app.state::<Hosting>().live).keys().cloned().collect();
    let store = store(&app.state::<Paths>());
    ids.into_iter().find(|id| {
        let Some(server) = store.get(id) else {
            return false;
        };
        let port = store.port_of(id).unwrap_or(core_hosting::DEFAULT_PORT);
        let mut ours = doors_of(app, &server);
        ours.extend([format!("127.0.0.1:{port}"), format!("localhost:{port}")]);
        if port == core_hosting::DEFAULT_PORT {
            ours.extend(["127.0.0.1".to_string(), "localhost".to_string()]);
        }
        ours.iter().any(|door| door.to_ascii_lowercase() == wanted)
    })
}

/// Keeps what playing a joined server needs until its game closes (replacing an earlier join of
/// the same instance).
async fn remember_join(app: &AppHandle, instance_id: String, joined: Joined) {
    let previous = lock(&app.state::<Hosting>().joined).insert(instance_id, joined);
    if let Some(previous) = previous {
        previous.forwarding.abort();
        if let Some(skins) = previous.skins {
            skins.abort();
        }
        previous.link.close();
        if let Some(endpoint) = previous.endpoint {
            endpoint.close().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_joined_server_is_listed_by_the_address_that_lasts() {
        let pick = |doors: &[&str]| lasting_address(&doors.iter().map(|door| door.to_string()).collect::<Vec<_>>());
        // As a host sends them: the same network, the router, the tunnel with its port, the tunnel.
        assert_eq!(pick(&["192.168.0.10:25565", "203.0.113.7:25565", "a.tun.ply.gg:63623", "a.tun.ply.gg"]).as_deref(), Some("a.tun.ply.gg"));
        assert_eq!(pick(&["192.168.0.10:25565", "203.0.113.7:25565", "play.example.net:25570"]).as_deref(), Some("play.example.net:25570"));
        assert_eq!(pick(&["192.168.0.10:25565", "203.0.113.7:25565"]).as_deref(), Some("203.0.113.7:25565"));
        assert_eq!(pick(&["192.168.0.10:25565"]), None, "an address at home changes, and means nothing elsewhere");
        assert_eq!(pick(&["not an address", ""]), None);
    }

    #[test]
    fn what_is_kept_about_joins_reads_older_files_and_keeps_the_way_in() {
        let old: JoinedRecord = serde_json::from_str(r#"{"instanceId":"castle","files":{"mods/a.jar":"00"}}"#).unwrap();
        assert_eq!((old.instance_id.as_str(), old.address.as_str(), &old.way, old.joined_at), ("castle", "", &None, 0));
        let way = JoinWay::Friend { code: "abc".into(), server_id: "castle-keep".into() };
        let record = JoinedRecord { address: "127.0.0.1:50001".into(), way: Some(way.clone()), joined_at: 5, ..old };
        let text = serde_json::to_string(&record).unwrap();
        assert!(text.contains(r#""way":{"kind":"friend","code":"abc","serverId":"castle-keep"}"#), "{text}");
        assert_eq!(serde_json::from_str::<JoinedRecord>(&text).unwrap().way, Some(way));
    }

    #[test]
    fn playit_addresses_are_told_from_the_players_own() {
        assert!(is_playit_address("salmon-crop.gl.joinmc.link"));
        assert!(is_playit_address("Wap-Eating.tun.ply.gg:64063"));
        assert!(is_playit_address("salmon-crop.joinmc.link."));
        assert!(!is_playit_address("play.example.com"));
        assert!(!is_playit_address("147.185.221.20:25565"));
        // A name that only mentions playit isn't one of its addresses.
        assert!(!is_playit_address("playit.example.com"));
        assert!(same_address("Salmon-Crop.gl.joinmc.link.", "salmon-crop.gl.joinmc.link"));
    }

    #[test]
    fn an_address_reads_the_same_from_the_list_and_the_connecting_line() {
        assert_eq!(door_key("Wap-Pea.tun.ply.gg"), "wap-pea.tun.ply.gg");
        assert_eq!(door_key(" play.example.net:25565 "), "play.example.net");
        assert_eq!(door_key("play.example.net:25566"), "play.example.net:25566");
    }
}
