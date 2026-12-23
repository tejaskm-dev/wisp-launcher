//! Servers that run on the phone itself. The app asks for them by the same names it asks a computer
//! for its own, so every screen works for both: the phone is just one more "computer", called
//! `phone`. Minecraft's server is a Java program, so the phone fetches Java the first time (see
//! `java`), and the core does the rest exactly as on a computer.

mod address;
mod content;
mod java;
mod players;
#[cfg(feature = "playit")]
mod playit;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wisp_core::HttpClient;
use wisp_core::hosting::install::{self, PrepareOptions};
use wisp_core::hosting::process::{self, ConsoleLine, Exit, RunState, ServerEvent, ServerProcess};
use wisp_core::hosting::properties::Properties;
use wisp_core::hosting::software::Software;
use wisp_core::hosting::{self as core, HostedServer, NewServer, ServerStore, look, mods, world};
use wisp_core::instances::Loader;
use wisp_core::launch::{self, GameFiles, LaunchUpdate};
use wisp_core::netlog::{Entry, Level, Log};
use wisp_core::snapshots::{NewSnapshot, SnapshotReason, Snapshots};
use wisp_core::tunnel::door::Door;
use wisp_core::tunnel::{self, Keys, Service};

use crate::{Tell, value};

/// What the phone is called among the computers.
pub const PHONE: &str = "phone";
const GONE: &str = "That server isn't on this phone any more.";
const STOP_FIRST: &str = "Stop the server first.";
/// The Java a server here runs with, and the first Minecraft that wants it.
const JAVA: u32 = 25;
const FIRST_YEAR: u32 = 26;
/// Downloads at a time: phones have less memory and slower storage than computers.
const AT_ONCE: usize = 6;

/// Where the app keeps the program that starts Java, when this phone can run servers.
#[derive(Deserialize, Clone)]
pub struct Place {
    pub starter: PathBuf,
}

#[derive(Clone)]
pub struct Host(Arc<Inside>);

struct Inside {
    /// Everything servers need lives here: the servers, Java, Minecraft's files.
    root: PathBuf,
    starter: PathBuf,
    client: HttpClient,
    downloads: HttpClient,
    log: Log,
    tell: Tell,
    live: Mutex<HashMap<String, Live>>,
    ended: Mutex<HashMap<String, (Exit, Option<String>)>>,
    /// What each server's address is up to.
    addresses: Mutex<HashMap<String, address::Now>>,
    /// Something changed that may have fixed the addresses that haven't come.
    wake: tokio::sync::Notify,
    /// Servers whose look changed while they ran: when that run started, and the new message.
    looks: Mutex<HashMap<String, (i64, String)>>,
    skins: players::Skins,
    #[cfg(feature = "playit")]
    playit: playit::Playit,
}

/// A server that's running, or getting there.
struct Live {
    preparing: Option<LaunchUpdate>,
    process: Option<Arc<ServerProcess>>,
    door: Option<Door>,
    keys: Keys,
    service: Arc<Service>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(work).await.map_err(|error| error.to_string())?
}

fn give<T: Serialize>(answer: T) -> Result<Value, String> {
    serde_json::to_value(answer).map_err(|error| error.to_string())
}

/// Whether servers of this Minecraft version run on the Java phones have.
fn runs_here(version: &str) -> bool {
    version.split('.').next().and_then(|year| year.parse::<u32>().ok()).is_some_and(|year| year >= FIRST_YEAR)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Create {
    name: String,
    game_version: String,
    loader: Loader,
    #[serde(default)]
    loader_version: Option<String>,
    eula: bool,
    #[serde(default)]
    software: Option<Software>,
    #[serde(default)]
    public: Option<bool>,
    /// Who runs it, by their name in the game: first on its list, and an operator.
    #[serde(default)]
    owner: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Changes {
    name: Option<String>,
    backups: Option<bool>,
    memory_mb: Option<u32>,
    #[serde(default)]
    automatic_memory: bool,
    /// An address of the player's own (empty takes it away).
    address: Option<String>,
    restart_every_hours: Option<u32>,
    aikar_flags: Option<bool>,
    jvm_args: Option<String>,
}

impl Host {
    pub fn new(dir: &str, place: Place, tell: Tell) -> Result<Self, String> {
        let root = PathBuf::from(dir).join("host");
        let client = wisp_core::http_client().map_err(|error| error.to_string())?;
        let downloads = wisp_core::download_client().map_err(|error| error.to_string())?;
        let host = Self(Arc::new(Inside {
            log: Log::new(root.join("connections.log")),
            skins: players::Skins::new(&root),
            #[cfg(feature = "playit")]
            playit: playit::Playit::default(),
            starter: place.starter,
            root,
            client,
            downloads,
            tell,
            live: Mutex::default(),
            ended: Mutex::default(),
            addresses: Mutex::default(),
            wake: tokio::sync::Notify::new(),
            looks: Mutex::default(),
        }));
        #[cfg(feature = "playit")]
        host.resume_link();
        Ok(host)
    }

    fn store(&self) -> ServerStore {
        ServerStore::new(self.0.root.join("servers"))
    }

    fn files(&self) -> GameFiles {
        GameFiles::new(self.0.root.join("game"))
    }

    fn snapshots(&self) -> Snapshots {
        Snapshots::new(self.0.root.join("backups"))
    }

    fn record(&self, id: &str) -> Result<(HostedServer, PathBuf), String> {
        let store = self.store();
        store.get(id).zip(store.dir_of(id)).ok_or_else(|| GONE.to_string())
    }

    /// Whether any server is kept here.
    pub fn used(&self) -> bool {
        !self.store().list().is_empty()
    }

    fn is_live(&self, id: &str) -> bool {
        lock(&self.0.live).contains_key(id)
    }

    fn process(&self, id: &str) -> Option<Arc<ServerProcess>> {
        lock(&self.0.live).get(id).and_then(|live| live.process.clone())
    }

    fn emit(&self, id: &str, mut change: Value) {
        change["serverId"] = json!(id);
        (self.0.tell)(json!({ "computer": PHONE, "name": "hosting", "payload": change }));
    }

    fn changed(&self, id: &str) {
        self.emit(id, json!({ "kind": "changed" }));
    }

    fn note(&self, id: Option<&str>, level: Level, area: &str, text: &str) {
        let _ = self.0.log.write(&Entry::new(now_ms(), level, area, text).server(id));
        (self.0.tell)(json!({ "computer": PHONE, "name": "connections", "payload": { "serverId": id } }));
    }

    /// Everything the app asks a computer about its servers, by the same names.
    pub async fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let id = || value::<String>(&params, "id");
        match method {
            "get_hosted_servers" => Ok(self.store().list().into_iter().map(|server| self.view(server)).collect()),
            "get_hosted_server" => self.view_of(&id()?),
            "create_hosted_server" => self.create(value(&params, "request")?).await,
            "agree_server_eula" => {
                let id = id()?;
                self.store().update(&id, |server| server.eula = true).map_err(|error| error.to_string())?;
                self.view_of(&id)
            }
            "start_hosted_server" => self.start(&id()?),
            "stop_hosted_server" => self.stop(&id()?).await,
            "restart_hosted_server" => {
                let id = id()?;
                self.stop(&id).await?;
                self.gone(&id, 100).await;
                self.start(&id)
            }
            "delete_hosted_server" => self.delete(&id()?).await,
            "update_hosted_server" => self.update(&id()?, value(&params, "changes")?),
            "send_server_command" => {
                let process = self.process(&id()?).ok_or("The server isn't running.")?;
                process.send(&value::<String>(&params, "command")?).await.map_err(|error| error.to_string())?;
                Ok(Value::Null)
            }
            "get_server_console" => give(self.process(&id()?).map(|process| process.console()).unwrap_or_default()),
            "get_server_properties" => give(Properties::read(&self.record(&id()?)?.1).pairs()),
            "set_server_properties" => self.set_properties(&id()?, value(&params, "values")?),
            "get_server_players" => self.players(&id()?),
            "set_server_player" => self.set_player(&id()?, value(&params, "list")?, &value::<String>(&params, "name")?, value(&params, "add")?).await,
            "get_server_content" => self.content(&id()?),
            "search_server_content" => self.search_content(&params).await,
            "install_server_content" => self.install_content(&id()?, &value::<String>(&params, "projectId")?).await,
            "get_server_content_updates" => self.content_updates(&id()?).await,
            "update_server_content" => self.update_content(&id()?, value(&params, "files")?).await,
            "set_server_content_enabled" => self.enable_content(&id()?, &value::<String>(&params, "file")?, value(&params, "enabled")?),
            "remove_server_content" => self.remove_content(&id()?, &value::<String>(&params, "file")?),
            "put_back_server_mod" => {
                let id = id()?;
                mods::put_back(&self.record(&id)?.1, &value::<String>(&params, "file")?).map_err(|error| error.to_string())?;
                self.view_of(&id)
            }
            "set_server_platform" => self.set_platform(&id()?, &value::<String>(&params, "platform")?).await,
            "companion_add_file" => self.add_file(&params).await,
            "get_project" => give(wisp_core::modrinth::project(&self.0.client, &id()?).await.map_err(|error| error.to_string())?),
            "get_server_backups" => {
                let (host, key) = (self.clone(), key_of(&id()?));
                blocking(move || give(host.snapshots().for_world(&key, world::WORLD))).await
            }
            "back_up_server" => self.back_up(&id()?).await,
            "restore_server_backup" => self.restore(&id()?, value(&params, "backup")?).await,
            "get_server_look" => self.look(&id()?),
            "set_server_look" => self.set_look(&id()?, value(&params, "motd")?, value(&params, "icon")?).await,
            "get_system_memory" => give(wisp_core::device::total_memory_mb()),
            "get_versions" => {
                let mut list = wisp_core::versions::game_versions(&self.0.client).await.map_err(|error| error.to_string())?;
                list.versions.retain(|version| runs_here(&version.id));
                give(list)
            }
            "get_server_software_versions" => {
                let mut found = value::<Software>(&params, "software")?.versions(&self.0.client).await.map_err(|error| error.to_string())?;
                found.retain(|version| runs_here(version));
                give(found)
            }
            "get_connection_log" => {
                let server: Option<String> = value(&params, "serverId")?;
                give(self.0.log.read(&|entry| server.is_none() || entry.server.is_none() || entry.server == server, 200))
            }
            // There's none of these on a phone.
            "get_received_reports" | "get_moderated_servers" => Ok(json!([])),
            "get_home" => Ok(json!({ "instances": [], "worlds": [] })),
            "get_notifications" => Ok(json!({ "items": [] })),
            "companion_seen" => Ok(Value::Null),
            "get_fence" => Ok(json!({ "works": false, "on": false })),
            other => self.address_call(other, &params).await,
        }
    }

    // ── What the screens show ──

    fn view_of(&self, id: &str) -> Result<Value, String> {
        Ok(self.view(self.store().get(id).ok_or(GONE)?))
    }

    fn view(&self, server: HostedServer) -> Value {
        let inside = &self.0;
        let store = self.store();
        let dir = store.root().join(&server.id);
        let properties = Properties::read(&dir);
        let port = store.port_of(&server.id).unwrap_or(core::DEFAULT_PORT);
        let is_true = |key: &str, otherwise: bool| properties.get(key).map_or(otherwise, |value| value.trim() == "true");
        let mod_count = core::mod_count(&dir);
        let shown = if server.software.is_some() { core::content::list(&server, &dir).iter().filter(|item| item.enabled).count() } else { mod_count };
        let picked = memory_for(mod_count);
        let (exit, failure) = lock(&inside.ended).get(&server.id).cloned().map_or((None, None), |(exit, failure)| (Some(exit), failure));
        let address = lock(&inside.addresses).get(&server.id).cloned().unwrap_or_default();
        let live = lock(&inside.live);
        let current = live.get(&server.id);
        let process = current.and_then(|live| live.process.clone());
        let state = match (&process, current) {
            (Some(process), _) => match process.state() {
                RunState::Starting => "starting",
                RunState::Running => "running",
                RunState::Stopping => "stopping",
                RunState::Crashed => "crashed",
                RunState::Stopped => "stopped",
            },
            (None, Some(_)) => "preparing",
            _ if exit.as_ref().is_some_and(|exit| exit.crashed) => "crashed",
            _ => "stopped",
        };
        let over = current.is_none();
        let mut view = json!({
            "state": state,
            "progress": current.and_then(|live| live.preparing.clone()),
            "players": process.as_ref().map(|process| process.players()).unwrap_or_default(),
            "maxPlayers": properties.get("max-players").and_then(|value| value.trim().parse::<u32>().ok()).unwrap_or(20),
            "port": port,
            "lanAddress": tunnel::lan_address().map(|ip| format!("{ip}:{port}")),
            "startedAt": process.as_ref().map(|process| process.started_at()),
            "readyAt": process.as_ref().and_then(|process| process.ready_at()),
            "exit": exit.filter(|_| over),
            "failure": failure.filter(|_| over),
            "effectiveMemoryMb": server.memory_mb.unwrap_or(picked),
            "automaticMemory": server.memory_mb.is_none(),
            "pickedMemoryMb": picked,
            "modCount": shown,
            "motd": properties.get("motd").unwrap_or_default(),
            "onlineMode": is_true("online-mode", true),
            "whitelist": is_true("white-list", false),
            "worldExists": dir.join(world::WORLD).join("level.dat").is_file(),
            "accounts": if !is_true("online-mode", true) { "offline" } else if players::THROUGH_WISP { "wisp" } else { "mojang" },
            "friendsIn": [],
            "setAside": mods::set_aside_list(&dir),
            "addressAsking": address.asking > 0,
            "addressProblem": address.problem.as_ref().map(|problem| &problem.message),
            "accountFull": address.problem.as_ref().is_some_and(|problem| problem.full),
            "addressRetryAt": address.retry_at,
            "voiceChat": false,
            "phonesCannot": "Phones and consoles can join a server on a computer.",
            // This one runs on the phone that's looking at it.
            "onPhone": true,
        });
        if let (Value::Object(view), Ok(Value::Object(record))) = (&mut view, serde_json::to_value(server)) {
            view.extend(record);
        }
        view
    }

    // ── Making and changing servers ──

    async fn create(&self, request: Create) -> Result<Value, String> {
        if !request.eula {
            return Err("Agree to the Minecraft EULA to host a server.".into());
        }
        if !runs_here(&request.game_version) {
            return Err(format!("Servers on a phone need Minecraft {FIRST_YEAR}.1 or newer."));
        }
        if request.software == Some(Software::Spigot) || matches!(request.loader, Loader::Forge) {
            return Err("That kind of server only runs on a computer.".into());
        }
        let owner = request.owner.as_deref().map(str::trim).filter(|name| !name.is_empty()).map(str::to_string);
        if owner.as_deref().is_some_and(|name| !core::players::valid_name(name)) {
            return Err("Minecraft names are 3 to 16 letters, numbers or underscores.".into());
        }
        let loader_version = match (request.loader, request.loader_version) {
            (Loader::Vanilla, _) => None,
            (_, Some(version)) => Some(version),
            (loader, None) => content::newest_loader(&self.0.client, loader, &request.game_version).await?,
        };
        let mut properties = vec![("online-mode".to_string(), "true".to_string())];
        if players::THROUGH_WISP {
            properties.push(("enforce-secure-profile".to_string(), "false".to_string()));
        }
        // A phone draws and sends less far than a computer.
        properties.extend([("view-distance", "7"), ("simulation-distance", "5"), ("max-players", "8"), ("broadcast-console-to-ops", "false")].map(|(key, value)| (key.to_string(), value.to_string())));
        let new = NewServer { name: request.name, game_version: request.game_version, loader: request.loader, loader_version, instance_id: None, icon: None, properties, software: request.software };
        let store = self.store();
        let server = store.create(new, now_ms()).map_err(|error| error.to_string())?;
        let server = store
            .update(&server.id, |server| {
                server.eula = true;
                server.playit_off = request.public == Some(false);
            })
            .map_err(|error| error.to_string())?;
        if let Some(owner) = owner {
            // The server is there either way; a name Mojang doesn't know can be put right on its page.
            if let Err(problem) = self.make_owner(&server.id, &owner).await {
                self.note(Some(&server.id), Level::Warn, "players", &format!("Couldn't put {owner} on the list: {problem}"));
            }
        }
        self.changed(&server.id);
        Ok(self.view(server))
    }

    fn update(&self, id: &str, changes: Changes) -> Result<Value, String> {
        let address = match changes.address.as_deref().map(str::trim) {
            None => None,
            Some("") => Some(None),
            Some(text) => {
                let parsed = wisp_core::servers::ServerAddress::parse(text).map_err(|_| format!("\"{text}\" isn't an address players can join. It looks like play.example.com or 147.185.221.20:25565."))?;
                Some(Some(parsed.port.map_or(parsed.host.clone(), |port| format!("{}:{port}", parsed.host))))
            }
        };
        let mut dropped = None;
        self.store()
            .update(id, |server| {
                if let Some(address) = address.filter(|address| *address != server.address) {
                    dropped = server.tunnel.take();
                    server.playit_off = true;
                    server.lost_address = None;
                    server.address = address;
                }
                if let Some(name) = changes.name {
                    server.name = name;
                }
                if let Some(backups) = changes.backups {
                    server.backups = backups;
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
                if changes.automatic_memory {
                    server.memory_mb = None;
                } else if let Some(memory) = changes.memory_mb {
                    server.memory_mb = Some(memory.clamp(512, 16 * 1024));
                }
            })
            .map_err(|error| error.to_string())?;
        self.drop_tunnels(dropped);
        self.changed(id);
        self.view_of(id)
    }

    async fn delete(&self, id: &str) -> Result<Value, String> {
        if self.is_live(id) {
            return Err(STOP_FIRST.into());
        }
        let (server, dir) = self.record(id)?;
        let (host, key) = (self.clone(), key_of(id));
        blocking(move || {
            std::fs::remove_dir_all(&dir).map_err(|error| format!("Couldn't delete it: {error}"))?;
            let snapshots = host.snapshots();
            for backup in snapshots.for_world(&key, world::WORLD) {
                let _ = snapshots.delete(&backup.id);
            }
            let _ = snapshots.collect_garbage();
            Ok(())
        })
        .await?;
        self.drop_tunnels(server.tunnel);
        lock(&self.0.ended).remove(id);
        lock(&self.0.addresses).remove(id);
        self.changed(id);
        Ok(Value::Null)
    }

    fn set_properties(&self, id: &str, values: Vec<(String, String)>) -> Result<Value, String> {
        let dir = self.record(id)?.1;
        let mut properties = Properties::read(&dir);
        for (key, value) in values {
            if !core::is_property_key(&key) {
                return Err(format!("\"{key}\" isn't a server setting."));
            }
            if key == "server-port" && !value.trim().parse::<u16>().is_ok_and(|port| port >= 1024) {
                return Err("The port is a number from 1024 to 65535.".into());
            }
            properties.set(&key, value.trim_end_matches(['\r', '\n']));
        }
        properties.write(&dir).map_err(|error| error.to_string())?;
        self.changed(id);
        give(properties.pairs())
    }

    // ── Running ──

    fn start(&self, id: &str) -> Result<Value, String> {
        let server = self.store().get(id).ok_or(GONE)?;
        if !server.eula {
            return Err("Agree to the Minecraft EULA to host a server.".into());
        }
        if let Some(other) = lock(&self.0.live).keys().find(|other| *other != id) {
            let name = self.store().get(other).map_or_else(|| "Another server".into(), |other| other.name);
            return Err(format!("{name} is on. A phone runs one server at a time: stop that one first."));
        }
        let keys = Keys::new().map_err(|error| error.to_string())?;
        {
            let mut live = lock(&self.0.live);
            if live.contains_key(id) {
                return Ok(self.view_unlocked(live, server));
            }
            live.insert(id.to_string(), Live { preparing: Some(LaunchUpdate::Checking), process: None, door: None, keys, service: Arc::default(), tasks: Vec::new() });
        }
        lock(&self.0.ended).remove(id);
        let task = tokio::spawn({
            let (host, id) = (self.clone(), id.to_string());
            async move {
                if let Err(message) = host.bring_up(&id).await {
                    if lock(&host.0.live).remove(&id).is_none() {
                        return;
                    }
                    host.note(Some(&id), Level::Problem, "server", &format!("Couldn't start: {message}"));
                    lock(&host.0.ended).insert(id.clone(), (Exit { code: None, crashed: true, reason: None }, Some(message.clone())));
                    host.emit(&id, json!({ "kind": "failed", "message": message }));
                    host.changed(&id);
                }
            }
        });
        if let Some(live) = lock(&self.0.live).get_mut(id) {
            live.tasks.push(task);
        }
        self.changed(id);
        self.view_of(id)
    }

    fn view_unlocked(&self, live: MutexGuard<'_, HashMap<String, Live>>, server: HostedServer) -> Value {
        drop(live);
        self.view(server)
    }

    /// Sets the server up (Java, Minecraft, its loader), and starts it.
    async fn bring_up(&self, id: &str) -> Result<(), String> {
        let report = {
            let (host, id) = (self.clone(), id.to_string());
            move |update: LaunchUpdate| {
                if let Some(live) = lock(&host.0.live).get_mut(&id) {
                    live.preparing = Some(update.clone());
                }
                host.emit(&id, json!({ "kind": "progress", "update": update }));
            }
        };
        let (server, dir) = self.record(id)?;
        java::ready(&self.0.downloads, &self.0.root, &self.0.starter, &report).await?;
        if server.backups && dir.join(world::WORLD).join("level.dat").is_file() {
            report(LaunchUpdate::Saving { world: server.name.clone() });
            // The server starts without it too: a full phone, say.
            if let Err(problem) = self.snapshot(&server, &dir, SnapshotReason::Auto, Some("Before the server started")).await {
                self.note(Some(id), Level::Warn, "server", &format!("Couldn't back up the world first: {problem}"));
            }
        }
        let files = self.files();
        let memory_mb = server.memory_mb.unwrap_or_else(|| memory_for(core::mod_count(&dir)));
        let mut jvm_args = Vec::new();
        if players::THROUGH_WISP {
            let skins = self.0.skins.server().await.ok_or("Couldn't start Wisp's skin service, which players on this server sign in through.")?;
            let injector = launch::authlib_injector(&self.0.downloads, &files, AT_ONCE, &report).await.map_err(|error| error.to_string())?;
            jvm_args = skins.jvm_args(&injector);
        }
        if server.aikar_flags {
            jvm_args.extend(core::AIKAR_FLAGS.iter().map(|flag| flag.to_string()));
        }
        jvm_args.extend(server.jvm_args.as_deref().map(core::split_args).unwrap_or_default());
        let java_paths = HashMap::from([(JAVA, self.0.starter.clone())]);
        let options = PrepareOptions { memory_mb, java_major: None, java_paths: &java_paths, jvm_args, concurrency: AT_ONCE };
        let mut plan = install::prepare(&self.0.downloads, &files, &server, &dir, &options, &report).await.map_err(|error| error.to_string())?;
        // The player agreed to it in the app (nothing starts otherwise).
        core::accept_eula(&dir).map_err(|error| error.to_string())?;
        self.keep_message(id, &dir);

        // As on a computer: Wisp takes players at the server's port and passes them on, so other
        // Wisps can come in the same way, with their skins and the server's mods.
        let (keys, service) = {
            let live = lock(&self.0.live);
            let entry = live.get(id).ok_or("The server stopped.")?;
            (entry.keys.clone(), entry.service.clone())
        };
        let port = self.store().port_of(id).unwrap_or(core::DEFAULT_PORT);
        let inner = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|listener| listener.local_addr()).map_err(|error| format!("Couldn't find a free port for the server: {error}"))?;
        let bind = Properties::read(&dir).get("server-ip").and_then(|ip| ip.trim().parse::<IpAddr>().ok()).filter(|ip| !ip.is_unspecified()).unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let inner = SocketAddr::new(bind, inner.port());
        *service.target.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(inner);
        *service.on_door.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(self.door_notes(id));
        let door = Door::open(port, inner, &keys, service.clone()).await.map_err(|_| format!("Another app on this phone is using port {port}. Change the server's port in its settings, or close that app."))?;
        plan.listen_on(inner.port());
        self.note(Some(id), Level::Info, "server", &format!("Starting. Players join on port {port}."));

        let events = {
            let (host, id) = (self.clone(), id.to_string());
            let seen = Mutex::new(Vec::<String>::new());
            Arc::new(move |event: ServerEvent| match event {
                ServerEvent::Lines { lines } => host.said(&id, lines),
                ServerEvent::Players { players } => {
                    let joined: Vec<String> = {
                        let mut seen = lock(&seen);
                        let joined = players.iter().filter(|player| !seen.contains(player)).cloned().collect();
                        for player in seen.iter().filter(|player| !players.contains(player)) {
                            host.note(Some(&id), Level::Info, "players", &format!("{player} left the game."));
                        }
                        seen.clone_from(&players);
                        joined
                    };
                    for name in joined {
                        host.0.skins.learn(&name);
                        host.note(Some(&id), Level::Info, "players", &format!("{name} joined the game."));
                    }
                    host.emit(&id, json!({ "kind": "players", "players": players }));
                }
                ServerEvent::State { .. } => host.changed(&id),
            })
        };
        let running = process::start(&plan, now_ms, events).map_err(|error| format!("Couldn't start Java: {error}"))?;
        {
            let mut live = lock(&self.0.live);
            let Some(entry) = live.get_mut(id) else {
                // Stopped while it was being set up.
                running.kill();
                return Ok(());
            };
            entry.process = Some(running.clone());
            entry.preparing = None;
            entry.door = Some(door);
        }
        let _ = self.store().update(id, |server| server.last_started = Some(now_ms()));
        let (watching, addressing) = (self.clone(), self.clone());
        let (one, other) = (id.to_string(), id.to_string());
        // Not among the server's own tasks: it's the one that ends those.
        tokio::spawn(async move { watching.see_out(&one, running).await });
        let address = tokio::spawn(async move { addressing.keep_address_while_live(&other).await });
        if let Some(live) = lock(&self.0.live).get_mut(id) {
            live.tasks.push(address);
        }
        self.changed(id);
        Ok(())
    }

    fn said(&self, id: &str, lines: Vec<ConsoleLine>) {
        self.emit(id, json!({ "kind": "lines", "lines": lines }));
    }

    /// Follows a running server until it ends, then tidies up after it.
    async fn see_out(&self, id: &str, running: Arc<ServerProcess>) {
        let mut state = running.watch_state();
        while *state.borrow_and_update() == RunState::Starting && state.changed().await.is_ok() {}
        let came_up = running.state() == RunState::Running;
        if came_up {
            self.note(Some(id), Level::Info, "server", "Up: players can join.");
            if let Some(server) = self.store().get(id) {
                self.ready_for_joins(id, &server).await;
                let saving = running.clone();
                let task = tokio::spawn(async move { save_often(&saving).await });
                if let Some(live) = lock(&self.0.live).get_mut(id) {
                    live.tasks.push(task);
                }
                if let Some(hours) = server.restart_every_hours.filter(|hours| *hours > 0) {
                    let (host, id, running) = (self.clone(), id.to_string(), running.clone());
                    let task = tokio::spawn(async move { host.restart_later(&id, &running, hours).await });
                    if let Some(live) = lock(&self.0.live).get_mut(&server.id) {
                        live.tasks.push(task);
                    }
                }
            }
        }
        let exit = running.wait().await;
        if let Some(ended) = lock(&self.0.live).remove(id) {
            for task in ended.tasks {
                task.abort();
            }
        }
        if let Some(now) = lock(&self.0.addresses).get_mut(id) {
            now.retry_at = None;
        }
        if let Ok((server, dir)) = self.record(id)
            && server.backups
            && dir.join(world::WORLD).join("level.dat").is_file()
        {
            let _ = self.snapshot(&server, &dir, SnapshotReason::Auto, Some("When the server stopped")).await;
        }
        let failure = match exit.reason {
            Some("eula") => Some("The server stopped at Minecraft's EULA. Agree to it for this server and start it again.".to_string()),
            Some("port") => Some("Another app on this phone is using the server's port.".to_string()),
            _ if exit.crashed && exit.code.is_none() => Some("Android ended the server, most likely to free memory. Close other apps, or give the server less memory in its settings, and start it again.".to_string()),
            _ if exit.crashed && !came_up => Some("The server gave up while it was starting. Its console says why, near the end. A mod or plugin that doesn't fit is the usual reason.".to_string()),
            _ if exit.crashed => Some("The server stopped unexpectedly. Its console shows the last thing it said.".to_string()),
            _ => None,
        };
        match &failure {
            Some(failure) => self.note(Some(id), Level::Problem, "server", &format!("Stopped: {failure}")),
            None => self.note(Some(id), Level::Info, "server", "Stopped."),
        }
        if let Some(message) = &failure {
            self.emit(id, json!({ "kind": "failed", "message": message }));
        }
        lock(&self.0.ended).insert(id.to_string(), (exit, failure));
        self.servers_stopped().await;
        self.changed(id);
    }

    async fn restart_later(&self, id: &str, running: &ServerProcess, hours: u32) {
        const WARN: Duration = Duration::from_secs(60);
        tokio::time::sleep(Duration::from_secs(u64::from(hours) * 3600) - WARN).await;
        let _ = running.send("say The server restarts in a minute.").await;
        tokio::time::sleep(WARN).await;
        // Its own task: stopping the server ends this one.
        let (host, id) = (self.clone(), id.to_string());
        tokio::spawn(async move {
            if host.stop(&id).await.is_ok() {
                host.gone(&id, 600).await;
                let _ = host.start(&id);
            }
        });
    }

    async fn stop(&self, id: &str) -> Result<Value, String> {
        match self.process(id) {
            Some(process) => {
                process.stop().await;
            }
            None => {
                if let Some(preparing) = lock(&self.0.live).remove(id) {
                    for task in preparing.tasks {
                        task.abort();
                    }
                }
            }
        }
        self.gone(id, 40).await;
        self.changed(id);
        self.view_of(id)
    }

    /// Waits for a stopped server to be tidied away, at most so many twentieths of a second.
    async fn gone(&self, id: &str, most: usize) {
        for _ in 0..most {
            if !self.is_live(id) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Stops every server, for when the phone wants the app gone.
    pub async fn stop_all(&self) {
        let running: Vec<String> = lock(&self.0.live).keys().cloned().collect();
        for id in running {
            let _ = self.stop(&id).await;
        }
    }

    // ── Backups ──

    async fn snapshot(&self, server: &HostedServer, dir: &Path, reason: SnapshotReason, label: Option<&str>) -> Result<Value, String> {
        let (snapshots, key, name, label, from) = (self.snapshots(), key_of(&server.id), server.name.clone(), label.map(str::to_string), dir.join(world::WORLD));
        blocking(move || give(snapshots.create(&from, NewSnapshot { instance_id: &key, world: world::WORLD, name: &name, reason, label, now: now_ms() }).map_err(|error| error.to_string())?)).await
    }

    async fn back_up(&self, id: &str) -> Result<Value, String> {
        let (server, dir) = self.record(id)?;
        if !dir.join(world::WORLD).join("level.dat").is_file() {
            return Err("The server has no world yet: it makes one the first time it starts.".into());
        }
        if let Some(process) = self.process(id) {
            let _ = process.send("save-all flush").await;
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        self.snapshot(&server, &dir, SnapshotReason::Manual, None).await
    }

    async fn restore(&self, id: &str, backup: String) -> Result<Value, String> {
        if self.is_live(id) {
            return Err(STOP_FIRST.into());
        }
        let (server, dir) = self.record(id)?;
        let snapshots = self.snapshots();
        if !snapshots.for_world(&key_of(id), world::WORLD).iter().any(|summary| summary.id == backup) {
            return Err("That backup belongs to another server.".into());
        }
        if dir.join(world::WORLD).join("level.dat").is_file() {
            self.snapshot(&server, &dir, SnapshotReason::BeforeRestore, Some("Before going back to an older backup")).await?;
        }
        blocking(move || snapshots.restore(&backup, &dir.join(world::WORLD)).map(|_| ()).map_err(|error| error.to_string())).await?;
        self.changed(id);
        Ok(Value::Null)
    }

    // ── How it looks in the game's server list ──

    fn look(&self, id: &str) -> Result<Value, String> {
        let dir = self.record(id)?.1;
        let started = self.process(id).map(|process| process.started_at());
        let changed = lock(&self.0.looks).get(id).cloned();
        Ok(json!({
            "waiting": started.is_some() && changed.as_ref().map(|(run, _)| *run) == started,
            "motd": changed.map_or_else(|| Properties::read(&dir).get("motd").unwrap_or_default().to_string(), |(_, motd)| motd),
            "icon": look::icon_of(&dir).map(|png| look::png_url(&png)),
        }))
    }

    async fn set_look(&self, id: &str, motd: String, icon: Option<String>) -> Result<Value, String> {
        let dir = self.record(id)?.1;
        let motd = motd.trim_end_matches(['\r', '\n']).to_string();
        let message = motd.clone();
        blocking(move || {
            look::set_icon(&dir, icon.as_deref())?;
            write_message(&dir, &message)
        })
        .await?;
        match self.process(id) {
            Some(process) => lock(&self.0.looks).insert(id.to_string(), (process.started_at(), motd)),
            None => lock(&self.0.looks).remove(id),
        };
        self.changed(id);
        self.look(id)
    }

    /// A message changed while the server ran, once more before it starts: a running server may
    /// have written its settings again, with the message it started with.
    fn keep_message(&self, id: &str, dir: &Path) {
        if let Some((_, motd)) = lock(&self.0.looks).remove(id) {
            let _ = write_message(dir, &motd);
        }
    }

    fn door_notes(&self, id: &str) -> tunnel::OnDoor {
        let (host, id) = (self.clone(), id.to_string());
        let told = AtomicBool::new(false);
        Arc::new(move |note| match note {
            tunnel::DoorNote::Game { from } => host.note(Some(&id), Level::Info, "door", &format!("A game came in {}.", if !from.ip().is_loopback() { format!("from {}", from.ip()) } else if host.record(&id).is_ok_and(|(server, _)| server.address.is_some()) { "through playit".to_string() } else { "from this phone".to_string() })),
            tunnel::DoorNote::GameEnded { after, broke: Some(error), .. } => host.note(Some(&id), Level::Warn, "door", &format!("A game's connection broke after {} s ({error}).", after.as_secs())),
            tunnel::DoorNote::ServerDown { .. } if !told.swap(true, Ordering::SeqCst) => host.note(Some(&id), Level::Warn, "door", "A game came in while the server was still starting."),
            tunnel::DoorNote::Wisp { known: false, .. } => host.note(Some(&id), Level::Info, "door", "A Wisp joining by the address knocked."),
            _ => {}
        })
    }
}

/// Saves the world every two minutes while people play. The game itself does every five, but Android
/// may end an app without a word.
async fn save_often(running: &ServerProcess) {
    loop {
        tokio::time::sleep(Duration::from_secs(120)).await;
        if !running.players().is_empty() && running.send("save-all").await.is_err() {
            return;
        }
    }
}

fn write_message(dir: &Path, motd: &str) -> Result<(), String> {
    let mut properties = Properties::read(dir);
    properties.set("motd", motd);
    properties.write(dir).map_err(|error| error.to_string())
}

fn key_of(id: &str) -> String {
    format!("server:{id}")
}

/// The memory a server gets on this phone: Android needs a good part for itself, and ends apps that
/// take too much.
fn memory_for(mod_count: usize) -> u32 {
    core::automatic_memory_mb(mod_count, wisp_core::device::total_memory_mb()).min(3072)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn makes_a_server_its_owner_runs() {
        let dir = std::env::temp_dir().join(format!("wisp-phone-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let engine = crate::Engine::new(&dir.to_string_lossy(), "Phone", "Test", Some(Place { starter: "nowhere".into() }), Arc::new(|_| {})).unwrap();
        let ask = |method: &str, params: Value| engine.clone().call("ask".into(), json!({ "computer": PHONE, "method": method, "params": params }));
        let computers = || engine.clone().call("computers".into(), json!({}));
        // The phone is only among the computers once it has a server.
        assert_eq!(computers().await.unwrap(), json!([]));
        let new = |version: &str, eula: bool| json!({ "request": { "name": "Pocket", "gameVersion": version, "loader": "vanilla", "eula": eula, "public": false, "owner": "Kaede_7", "properties": [], "world": null } });
        assert!(ask("create_hosted_server", new("26.3", false)).await.unwrap_err().contains("EULA"));
        assert!(ask("create_hosted_server", new("1.21.4", true)).await.unwrap_err().contains("26.1"));

        let server = ask("create_hosted_server", new("26.3", true)).await.unwrap();
        let id = server["id"].clone();
        assert_eq!((&server["state"], &server["whitelist"], &server["playitOff"], &server["onPhone"]), (&json!("stopped"), &json!(true), &json!(true), &json!(true)));
        assert_eq!(computers().await.unwrap()[0]["id"], PHONE);
        let players = ask("get_server_players", json!({ "id": id })).await.unwrap();
        assert_eq!((&players["whitelist"][0]["name"], &players["ops"][0]["name"]), (&json!("Kaede_7"), &json!("Kaede_7")));

        // Without a Java to start, it says so rather than hanging.
        ask("start_hosted_server", json!({ "id": id })).await.unwrap();
        let mut now = Value::Null;
        for _ in 0..100 {
            now = ask("get_hosted_server", json!({ "id": id })).await.unwrap();
            if now["state"] == "crashed" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(now["failure"], "This copy of Wisp can't run servers on this phone.");

        ask("delete_hosted_server", json!({ "id": id })).await.unwrap();
        assert_eq!(computers().await.unwrap(), json!([]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_versions_java_25_runs() {
        assert!(runs_here("26.1") && runs_here("26.4.1") && runs_here("27.1"));
        assert!(!runs_here("1.21.11") && !runs_here("25w14a") && !runs_here(""));
    }
}
