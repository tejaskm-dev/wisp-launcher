//! Who gets in, who runs the server, and how players sign in.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use wisp_core::accounts::{offline_uuid, valid_username};
use wisp_core::hosting::HostedServer;
use wisp_core::hosting::pack::Pack;
use wisp_core::hosting::players::{self, List};
use wisp_core::hosting::process::RunState;
use wisp_core::hosting::properties::Properties;
use wisp_core::skin_server::{self, Guests, KnownNames, Lookup, Names, Player, Skin, SkinServer, Trusted, Who};
use wisp_core::tunnel::{Ask, Upload};

use super::{Host, give, now_ms};

/// Testers' builds let players in by name, signed in through Wisp (as their computers do); others
/// check Microsoft accounts.
pub const THROUGH_WISP: bool = cfg!(debug_assertions) || matches!(option_env!("WISP_TESTER"), Some(set) if is_one(set));

const fn is_one(text: &str) -> bool {
    matches!(text.as_bytes(), b"1")
}

/// The seed of the key every tester's Wisp trusts (a build secret).
const SKIN_SEED: Option<&str> = option_env!("WISP_SKIN_SEED");

/// The service that players' games ask who somebody is and what they wear.
pub struct Skins {
    root: PathBuf,
    guests: Guests,
    trusted: Trusted,
    names: KnownNames,
    server: tokio::sync::OnceCell<Option<SkinServer>>,
}

impl Skins {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            guests: Guests::default(),
            trusted: Trusted::default(),
            names: Arc::new(std::sync::RwLock::new(Names::load(root.join("names.json")))),
            server: tokio::sync::OnceCell::new(),
        }
    }

    pub async fn server(&self) -> Option<SkinServer> {
        self.server.get_or_init(|| self.start()).await.clone()
    }

    async fn start(&self) -> Option<SkinServer> {
        let path = self.root.join("signing-key.der");
        let key = tokio::task::spawn_blocking(move || match SKIN_SEED.map(str::trim).filter(|seed| !seed.is_empty()) {
            Some(seed) => skin_server::shared_key(seed.as_bytes()),
            None => {
                if let Some(folder) = path.parent() {
                    std::fs::create_dir_all(folder)?;
                }
                skin_server::load_or_make_key(&path)
            }
        })
        .await
        .ok()?
        .ok()?;
        let guests = self.guests.clone();
        let lookup: Lookup = Arc::new(move |who| {
            let found = {
                let guests = guests.read().unwrap_or_else(|poisoned| poisoned.into_inner());
                match who {
                    Who::Uuid(asked) => guests.get(&asked.replace('-', "").to_lowercase()).cloned(),
                    Who::Name(asked) | Who::Joining(asked) => guests.values().find(|guest| guest.name.eq_ignore_ascii_case(asked)).cloned(),
                }
            };
            found.or_else(|| match who {
                // Asked for by name (the server's list, say): an offline player.
                Who::Name(name) if valid_username(name) => Some(Player { uuid: offline_uuid(name), name: name.to_string(), skin: None }),
                _ => None,
            })
        });
        skin_server::start_named(key, lookup, None, Some(self.trusted.clone()), Some(self.names.clone()), None, skin_server::HAND_IN_WAIT).await.ok()
    }

    /// Remembers how a player writes their name: for offline players its case decides who it is.
    pub fn learn(&self, name: &str) {
        self.names.write().unwrap_or_else(|poisoned| poisoned.into_inner()).learn(name);
    }

    fn written(&self, typed: &str) -> String {
        self.names.read().unwrap_or_else(|poisoned| poisoned.into_inner()).written(typed).map_or_else(|| typed.to_string(), str::to_string)
    }
}

/// Whether the server lets a player in by name: not banned, and on its list when it keeps one.
fn admits(dir: &Path, name: &str) -> bool {
    let on = |list| players::read(dir, list).iter().any(|entry| entry.name.eq_ignore_ascii_case(name));
    let listed = Properties::read(dir).get("white-list").is_some_and(|value| value.trim() == "true");
    valid_username(name) && !on(List::Banned) && (!listed || on(List::Whitelist) || on(List::Ops))
}

impl Host {
    pub(super) fn players(&self, id: &str) -> Result<Value, String> {
        let dir = self.record(id)?.1;
        Ok(json!({
            "whitelist": players::read(&dir, List::Whitelist),
            "ops": players::read(&dir, List::Ops),
            "banned": players::read(&dir, List::Banned),
            "online": self.process(id).map(|process| process.players()).unwrap_or_default(),
        }))
    }

    pub(super) async fn set_player(&self, id: &str, list: List, name: &str, add: bool) -> Result<Value, String> {
        let name = name.trim();
        if !players::valid_name(name) {
            return Err("Minecraft names are 3 to 16 letters, numbers or underscores.".into());
        }
        let dir = self.record(id)?.1;
        let name = self.0.skins.written(name);
        if add {
            self.0.skins.learn(&name);
        }
        match self.process(id).filter(|process| !process.state().is_over()) {
            Some(process) => {
                process.send(&list.command(add, &name)).await.map_err(|error| error.to_string())?;
                // The server writes its file a moment later.
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
            None if add => {
                let checked = Properties::read(&dir).get("online-mode").is_none_or(|value| value.trim() == "true");
                let entry = if checked && !THROUGH_WISP {
                    players::mojang_profile(&self.0.client, &name).await?.ok_or(format!("Mojang has no player called {name}."))?
                } else {
                    players::Entry { uuid: offline_uuid(&name), name: name.clone() }
                };
                players::add(&dir, list, &entry.name, &entry.uuid, now_ms()).map_err(|error| error.to_string())?;
            }
            None => {
                for entry in players::read(&dir, list).into_iter().filter(|entry| entry.name.eq_ignore_ascii_case(&name)) {
                    players::remove(&dir, list, &entry.name).map_err(|error| error.to_string())?;
                }
            }
        }
        self.changed(id);
        self.players(id)
    }

    /// Whoever makes a server gets in, and may do everything on it.
    pub(super) async fn make_owner(&self, id: &str, name: &str) -> Result<(), String> {
        for list in [List::Whitelist, List::Ops] {
            self.set_player(id, list, name, true).await?;
        }
        Ok(())
    }

    /// Lets other Wisps come in through the server's address: who they are, their skins, and the
    /// mods players need.
    pub(super) async fn ready_for_joins(&self, id: &str, server: &HostedServer) {
        let Some(service) = super::lock(&self.0.live).get(id).map(|live| live.service.clone()) else { return };
        let Ok((_, dir)) = self.record(id) else { return };
        let write = |error: std::sync::PoisonError<_>| error.into_inner();
        let mut skin_port = None;
        if THROUGH_WISP && let Some(skins) = self.0.skins.server().await {
            skin_port = Some(skins.port);
            *service.skins.write().unwrap_or_else(write) = Some(std::net::SocketAddr::new(std::net::Ipv4Addr::LOCALHOST.into(), skins.port));
            *service.skin_key.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(skins.public_key.clone());
            let guests = self.0.skins.guests.clone();
            *service.on_player.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(move |upload: Upload| {
                use base64::Engine as _;
                if !valid_username(&upload.name) {
                    return;
                }
                let png = upload.png.as_deref().and_then(|png| base64::engine::general_purpose::STANDARD.decode(png).ok()).filter(|png| skin_server::valid_skin(png));
                let player = Player { uuid: upload.uuid.clone(), name: upload.name.clone(), skin: png.map(|png| Skin { png, slim: upload.slim }) };
                guests.write().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(upload.uuid, player);
            }));
        }
        let (host, at) = (self.clone(), dir.clone());
        *service.on_ask.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(move |ask: &Ask| {
            let uuid = ask.uuid.replace('-', "").to_ascii_lowercase();
            let fine = uuid.len() == 32 && admits(&at, &ask.name);
            if fine {
                host.0.skins.learn(&ask.name);
                let mut guests = host.0.skins.guests.write().unwrap_or_else(|poisoned| poisoned.into_inner());
                guests.entry(uuid.clone()).and_modify(|guest| guest.name = ask.name.clone()).or_insert_with(|| Player { uuid, name: ask.name.clone(), skin: None });
            }
            fine
        }));
        let pack = {
            let (server, dir) = (server.clone(), dir.clone());
            tokio::task::spawn_blocking(move || Pack::from_server_mods(&server, &dir)).await
        };
        let Ok(mut pack) = pack else { return };
        // What Modrinth has comes from Modrinth rather than from the phone.
        let unknown: Vec<String> = pack.files.iter().filter(|file| file.url.is_none()).map(|file| file.sha1.clone()).collect();
        if !unknown.is_empty()
            && let Ok(found) = wisp_core::modrinth::versions_by_hashes(&self.0.client, &unknown).await
        {
            for file in pack.files.iter_mut().filter(|file| file.url.is_none()) {
                file.url = found.get(&file.sha1).and_then(|version| version.files.iter().find(|candidate| candidate.sha1.as_deref() == Some(file.sha1.as_str()))).map(|candidate| candidate.url.clone());
            }
        }
        let mut pack = pack.cleaned();
        pack.skin_port = skin_port;
        let files: HashMap<String, PathBuf> = pack.files.iter().map(|file| (file.sha1.clone(), dir.join(&file.path))).collect();
        *service.files.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = files;
        *service.manifest.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = serde_json::to_vec(&pack).unwrap_or_default();
    }

    /// Whether the server is up (not just on its way).
    pub(super) fn is_up(&self, id: &str) -> bool {
        self.process(id).is_some_and(|process| process.state() == RunState::Running)
    }

    pub(super) fn answer<T: serde::Serialize>(&self, what: T) -> Result<Value, String> {
        give(what)
    }
}
