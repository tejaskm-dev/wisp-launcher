//! Phones, tablets and Windows' own Minecraft (Bedrock) on a Java server. Geyser translates
//! between the two games and Floodgate lets those players in with their Xbox account; Wisp puts
//! both in, keeps them current (phones update themselves, and an old Geyser stops taking them),
//! and writes the few settings they need.
//!
//! Since Bedrock 26.60 (October 2026) a phone finds a server over TCP and then plays over UDP
//! ("NetherNet"). From outside, playit does the finding for a tunnel's name, given that tunnel's
//! token; on the same network Geyser does it itself, on its own port.
//!
//! It only works where a player without mods could join: phones can't run them.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::Digest as _;

use super::players::List;
use super::properties::Properties;
use super::{HostedServer, content};
use crate::HttpClient;
use crate::instances::Loader;
use crate::launch::{self, Download};
use crate::modrinth;

/// Bedrock's own port. Players through playit always use it, whatever the port is here.
pub const DEFAULT_PORT: u16 = 19132;
/// Where playit answers phones for its tunnels.
const SIGNALING: &str = "https://nethernet.playit.gg";
const BUILDS: &str = "https://download.geysermc.org/v2/projects";
const GEYSER: &str = "geyser";
/// Geyser's builds are looked at again at a start this long after the last look. Phones update
/// by themselves, and one that's newer than Geyser can't come in.
const LOOK_AGAIN_MS: i64 = 6 * 60 * 60 * 1000;
/// The oldest Minecraft version Geyser's plugin runs on.
const OLDEST: &str = "1.20.5";

/// Phones on a server, as Wisp set them up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Phones {
    /// Where Geyser listens on this computer (TCP and UDP).
    pub port: u16,
    /// The playit tunnel phones come in through from anywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tunnel: Option<String>,
    /// That tunnel's name, which players type (with port 19132).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The jars Wisp put in for it: turning phones off takes these out again.
    #[serde(default)]
    pub files: Vec<String>,
    /// The builds of the ones from GeyserMC itself ("geyser" → 1351).
    #[serde(default)]
    pub builds: BTreeMap<String, u32>,
    /// When their builds were last looked at (Unix milliseconds).
    #[serde(default)]
    pub checked: i64,
    /// The server only took signed chat before (it does again once phones are off).
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub signed_chat: bool,
    /// Phone players to put on a list once the server knows who they are, by their name there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<Waiting>,
}

/// A phone player nobody could look up when they were added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    pub list: List,
    /// With the dot: ".Mr_Fox".
    pub name: String,
}

/// The kind of server Geyser runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Paper and its kin: plugins.
    Plugins,
    Fabric,
    NeoForge,
}

fn kind(server: &HostedServer) -> Result<Kind, String> {
    match (server.software, server.loader) {
        (Some(_), _) if crate::loaders::compare_versions(&server.game_version, OLDEST).is_lt() => Err(format!("Phones need a server on Minecraft {OLDEST} or newer. This one is {}.", server.game_version)),
        (Some(_), _) => Ok(Kind::Plugins),
        (None, Loader::Fabric) => Ok(Kind::Fabric),
        (None, Loader::NeoForge) => Ok(Kind::NeoForge),
        (None, Loader::Vanilla) => Err("A plain Vanilla server can't take phones. A Paper server plays the same and can.".into()),
        (None, other) => Err(format!("Phones come in through Geyser, which has no {} version. It runs on Paper, Fabric and NeoForge servers.", other.display_name())),
    }
}

/// Why phones can't join this server whatever is done about it; none when they could.
pub fn cannot(server: &HostedServer) -> Option<String> {
    kind(server).err()
}

/// The Minecraft versions Geyser takes phones to right now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Versions {
    /// The one it speaks itself.
    pub geysers: String,
    /// The ones its newest build runs on, as a Fabric and as a NeoForge mod.
    pub fabric: Vec<String>,
    pub neoforge: Vec<String>,
}

pub async fn versions(client: &HttpClient) -> Result<Versions, String> {
    let geysers = geysers_version(client).await?;
    // Builds left behind on an older version can't take today's phones: only the newest counts.
    let newest = async |loader: &str| {
        let mut builds = modrinth::project_versions(client, GEYSER, &[loader], &[geysers.as_str()]).await.map_err(|error| format!("Couldn't ask Modrinth about Geyser: {error}"))?;
        builds.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        Ok::<_, String>(builds.into_iter().next().map(|build| build.game_versions).unwrap_or_default())
    };
    let (fabric, neoforge) = (newest("fabric").await?, newest("neoforge").await?);
    Ok(Versions { fabric, neoforge, geysers })
}

/// A version's line: 26.4.1 is on 26.4, and 1.21.11 on 1.21.
fn line(version: &str) -> &str {
    version.match_indices('.').nth(1).map_or(version, |(at, _)| &version[..at])
}

/// Whether Geyser runs on this server's Minecraft version now. As a mod it's only on its own
/// version; as a plugin on older ones too, with ViaVersion's help. A line newer than its own moves
/// what it holds on to, and it stops as it starts (Paper 26.4.1 with Geyser on 26.3 did).
pub fn fits(server: &HostedServer, versions: &Versions) -> bool {
    match kind(server) {
        Ok(Kind::Plugins) => !crate::loaders::compare_versions(line(&server.game_version), line(&versions.geysers)).is_gt(),
        Ok(Kind::Fabric) => versions.fabric.contains(&server.game_version),
        Ok(Kind::NeoForge) => versions.neoforge.contains(&server.game_version),
        Err(_) => false,
    }
}

/// What phones need to join this server, in words, for the switch that lets them in.
pub fn needs(server: &HostedServer, versions: Option<&Versions>) -> String {
    const WHO: &str = "Minecraft on phones, tablets and Windows";
    let loader = server.loader.display_name();
    match (kind(server), versions) {
        (Err(why), _) => why,
        (Ok(Kind::Plugins), Some(versions)) if !fits(server, versions) => {
            let runs = server.software.map_or("Paper", |software| software.display_name());
            format!("Phones can join {runs} servers on Minecraft {OLDEST} to {} for now, and this one is {}. Geyser, which lets them in, isn't on it yet: this works once it is.", versions.geysers, server.game_version)
        }
        (Ok(Kind::Plugins), _) => format!("{WHO}, whatever version they're on. Wisp adds what lets them in and keeps it up to date. Consoles mostly can't."),
        (Ok(_), Some(versions)) if !fits(server, versions) => format!("On {loader} servers phones can join on Minecraft {} for now, and this one is {}. A Paper server takes them on {OLDEST} to {}.", versions.geysers, server.game_version, versions.geysers),
        (Ok(_), Some(versions)) => format!("{WHO}. On {loader} servers this works on Minecraft {} for now, with mods that add no blocks or items. Consoles mostly can't.", versions.geysers),
        (Ok(_), None) => format!("{WHO}. On {loader} servers this only works on the Minecraft version Geyser is on, with mods that add no blocks or items."),
    }
}

/// A port for a server's phones: Bedrock's own, unless another server here has it.
pub fn pick_port(taken: &[u16]) -> u16 {
    (DEFAULT_PORT..DEFAULT_PORT + 200).find(|port| !taken.contains(port)).unwrap_or(DEFAULT_PORT)
}

/// Phones can't sign their chat the way Java players do, and a server that insists drops what
/// they say: it stops insisting while they can join, and does as before once they can't.
pub fn let_them_talk(dir: &Path, phones: &mut Phones, on: bool) -> std::io::Result<()> {
    const SIGNED: &str = "enforce-secure-profile";
    let mut properties = Properties::read(dir);
    if on && properties.get(SIGNED).is_none_or(|value| value.trim() != "false") {
        phones.signed_chat = true;
        properties.set(SIGNED, "false");
        properties.write(dir)?;
    } else if !on && std::mem::take(&mut phones.signed_chat) {
        properties.set(SIGNED, "true");
        properties.write(dir)?;
    }
    Ok(())
}

/// Whether it's time to look for newer builds.
pub fn due(phones: &Phones, now: i64) -> bool {
    now - phones.checked > LOOK_AGAIN_MS
}

// ── What goes in the server ──

#[derive(Deserialize)]
struct Build {
    build: u32,
    downloads: BTreeMap<String, BuildFile>,
}

#[derive(Deserialize)]
struct BuildFile {
    name: String,
    sha256: String,
}

/// The jars in the server's plugins or mods folder, on or off.
fn jars(server: &HostedServer, dir: &Path) -> HashSet<String> {
    content::list(server, dir).into_iter().map(|item| item.file).collect()
}

/// Whether a jar is one of the ones that let phones in (and not something they need, like
/// Fabric API, which other mods may want too).
fn is_ours(file: &str) -> bool {
    let name = file.to_ascii_lowercase();
    ["geyser", "floodgate", "viaversion", "viabackwards"].iter().any(|ours| name.starts_with(ours))
}

/// Puts in Geyser and Floodgate, or newer builds of them, and on Paper servers what lets their
/// players onto any Minecraft version. Ones added by hand stay as they are.
/// Says what came in.
pub async fn install(client: &HttpClient, server: &HostedServer, dir: &Path, phones: &mut Phones) -> Result<Vec<String>, String> {
    let kind = kind(server)?;
    // One that was turned off is the one to use.
    for item in content::list(server, dir).into_iter().filter(|item| !item.enabled && is_ours(&item.file)) {
        let _ = content::set_enabled(server, dir, &item.file, true);
    }
    let before = jars(server, dir);
    let mut came = Vec::new();
    match kind {
        Kind::Plugins => {
            let geysers = geysers_version(client).await?;
            for project in [GEYSER, "floodgate"] {
                if let Some(title) = plugin(client, server, dir, project, &before, phones).await? {
                    came.push(title);
                }
            }
            // Geyser's players are on its own version of Minecraft. ViaVersion lets newer players
            // onto an older server, ViaBackwards older ones onto a newer server. Both, always: the
            // server or Geyser may move on, and players on computers get the same out of it.
            let needed = server.game_version != geysers;
            for project in ["viaversion", "viabackwards"] {
                match content::install(client, server, dir, project).await {
                    Ok(names) => came.extend(names),
                    Err(problem) if needed => return Err(problem),
                    Err(_) => {}
                }
            }
        }
        Kind::Fabric | Kind::NeoForge => {
            let versions = versions(client).await?;
            if !fits(server, &versions) {
                return Err(needs(server, Some(&versions)));
            }
            for project in [GEYSER, "floodgate"] {
                came.extend(content::install(client, server, dir, project).await?);
            }
        }
    }
    let now = jars(server, dir);
    phones.files.retain(|file| now.contains(file));
    let added: Vec<String> = now.difference(&before).filter(|file| is_ours(file) && !phones.files.contains(file)).cloned().collect();
    phones.files.extend(added);
    phones.files.sort();
    Ok(came)
}

/// The newest Minecraft version Geyser speaks.
async fn geysers_version(client: &HttpClient) -> Result<String, String> {
    let project = modrinth::project(client, GEYSER).await.map_err(|error| format!("Couldn't ask Modrinth about Geyser: {error}"))?;
    project.game_versions.into_iter().max_by(|a, b| crate::loaders::compare_versions(a, b)).ok_or_else(|| "Modrinth lists no Minecraft version for Geyser.".into())
}

/// A plugin from GeyserMC's own downloads (Floodgate's plugin is nowhere else), checked against
/// the SHA-256 they give. None when it's current, or was added by hand.
async fn plugin(client: &HttpClient, server: &HostedServer, dir: &Path, project: &str, before: &HashSet<String>, phones: &mut Phones) -> Result<Option<String>, String> {
    let folder = dir.join(content::folder_of(server).ok_or("This server takes no plugins.")?);
    let theirs = before.iter().any(|file| file.to_ascii_lowercase().starts_with(project) && !phones.files.contains(file));
    if theirs {
        return Ok(None);
    }
    let title = if project == GEYSER { "Geyser" } else { "Floodgate" };
    let latest: Build = launch::fetch_json(client, &format!("{BUILDS}/{project}/versions/latest/builds/latest")).await.map_err(|error| format!("Couldn't ask GeyserMC for {title}: {error}"))?;
    let file = latest.downloads.get("spigot").ok_or_else(|| format!("GeyserMC has no {title} for this server."))?;
    let plain = file.name.ends_with(".jar") && !file.name.contains(['/', '\\', ':']) && !file.name.starts_with('.');
    if !plain {
        return Err(format!("GeyserMC's {title} has an odd file name."));
    }
    let target = folder.join(&file.name);
    if phones.builds.get(project) == Some(&latest.build) && target.is_file() {
        return Ok(None);
    }
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    // Beside the plugins folder, so a server never reads half of one.
    let arriving = dir.join(format!(".{}.part", file.name));
    let _ = std::fs::remove_file(&arriving);
    let url = format!("{BUILDS}/{project}/versions/latest/builds/{}/downloads/spigot", latest.build);
    let download = Download { url, path: arriving.clone(), sha1: None, size: None, executable: false };
    launch::download_with_progress(client, vec![download], 1, &|_| {}).await.map_err(|error| format!("Couldn't download {title}: {error}"))?;
    let (checked, wanted) = (arriving.clone(), file.sha256.to_ascii_lowercase());
    let right = tokio::task::spawn_blocking(move || std::fs::read(checked).is_ok_and(|bytes| launch::hex(&sha2::Sha256::digest(&bytes)) == wanted)).await.unwrap_or(false);
    if !right {
        let _ = std::fs::remove_file(&arriving);
        return Err(format!("{title} came down damaged. Try again."));
    }
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&arriving, &target).map_err(|error| format!("Couldn't put {title} in the server: {error}"))?;
    phones.builds.insert(project.to_string(), latest.build);
    if project == GEYSER {
        content::remember(dir, &file.name, "wKkoqHrH");
    }
    Ok(Some(title.to_string()))
}

/// Takes out what Wisp put in for phones. Their settings stay: Floodgate's key among them, so
/// everyone who played keeps their things if phones come back.
pub fn remove(server: &HostedServer, dir: &Path, phones: &Phones) -> std::io::Result<()> {
    for file in phones.files.iter().filter(|file| is_ours(file)) {
        if let Some(path) = content::path_of(server, dir, file) {
            std::fs::remove_file(path)?;
        }
        content::forget(dir, file);
    }
    forget_skins(server, dir);
    show_skins(server, dir, false)
}

/// The mods on this server its players need too, by name: with any of these, a phone can't join.
/// (`Err` never: what can't be looked up isn't held against it.)
pub async fn mods_phones_lack(client: &HttpClient, server: &HostedServer, dir: &Path) -> Vec<String> {
    if server.software.is_some() {
        return Vec::new();
    }
    let mods = dir.join("mods");
    let items: Vec<_> = content::list(server, dir).into_iter().filter(|item| item.enabled && !is_ours(&item.file)).collect();
    let read = items.iter().map(|item| (item.name.clone(), mods.join(&item.file))).collect::<Vec<_>>();
    let looked: Vec<(String, bool, Option<String>)> = tokio::task::spawn_blocking(move || {
        read.into_iter().map(|(name, path)| (name, adds_things(&path), super::pack::hash_file(&path).map(|(sha1, _)| sha1))).collect()
    })
    .await
    .unwrap_or_default();
    let hashes: Vec<String> = looked.iter().filter(|(_, adds, _)| !adds).filter_map(|(_, _, sha1)| sha1.clone()).collect();
    let versions = modrinth::versions_by_hashes(client, &hashes).await.unwrap_or_default();
    let projects: Vec<String> = versions.values().map(|version| version.project_id.clone()).collect::<HashSet<_>>().into_iter().collect();
    // Libraries are marked as needed on both sides by habit; they add nothing a phone would miss.
    let needed: HashSet<String> = modrinth::projects(client, &projects)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|project| project.client_side == "required" && project.server_side == "required" && !project.categories.iter().any(|category| category == "library"))
        .map(|project| project.id)
        .collect();
    let mut lacking: Vec<String> = looked
        .into_iter()
        .filter(|(_, adds, sha1)| *adds || sha1.as_ref().and_then(|sha1| versions.get(sha1)).is_some_and(|version| needed.contains(&version.project_id)))
        .map(|(name, _, _)| name)
        .collect();
    lacking.sort_by_key(|name| name.to_lowercase());
    lacking.dedup();
    lacking
}

/// Whether a mod adds blocks or items of its own (it has their looks inside): the game turns
/// away players who don't have those, whatever its labels say.
fn adds_things(jar: &Path) -> bool {
    let Ok(file) = std::fs::File::open(jar) else { return false };
    let Ok(archive) = zip::ZipArchive::new(std::io::BufReader::new(file)) else { return false };
    let adds = |name: &str| {
        let Some((space, rest)) = name.strip_prefix("assets/").and_then(|rest| rest.split_once('/')) else { return false };
        space != "minecraft" && name.ends_with(".json") && (rest.starts_with("blockstates/") || rest.starts_with("items/") || rest.starts_with("models/item/"))
    };
    archive.file_names().flatten().any(|name| adds(&name))
}

// ── Geyser's settings ──

/// How phones reach the server.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Way<'a> {
    /// From anywhere through playit, and straight in on the same network. The token is the
    /// tunnel's; none keeps the one in the settings.
    Playit(Option<&'a str>),
    /// The router lets them in.
    Router,
    /// Only on the same network.
    Here,
}

/// Geyser's own folder in the server.
pub fn config_dir(server: &HostedServer, dir: &Path) -> Option<PathBuf> {
    Some(match kind(server).ok()? {
        Kind::Plugins => dir.join("plugins").join("Geyser-Spigot"),
        Kind::Fabric => dir.join("config").join("Geyser-Fabric"),
        Kind::NeoForge => dir.join("config").join("Geyser-NeoForge"),
    })
}

/// Sets what phones need in Geyser's settings, leaving every other line as it is (made when
/// Geyser hasn't run yet; it uses its own defaults for what isn't there). Says if it changed.
pub fn write_config(server: &HostedServer, dir: &Path, port: u16, way: Way<'_>) -> std::io::Result<bool> {
    let folder = config_dir(server, dir).ok_or_else(|| std::io::Error::other("this server can't take phones"))?;
    let path = folder.join("config.yml");
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = before.lines().map(str::to_string).collect();
    let fresh = lines.iter().all(|line| line.trim().is_empty());
    let playit = matches!(way, Way::Playit(_));
    set(&mut lines, &["bedrock", "port"], &port.to_string());
    if fresh || get(&lines, &["bedrock", "transport"]).is_none_or(|transport| transport != "nethernet") {
        set(&mut lines, &["bedrock", "transport"], "nethernet");
    }
    if get(&lines, &["bedrock", "webrtc-port"]).is_some_and(|port| port != "0") {
        set(&mut lines, &["bedrock", "webrtc-port"], "0");
    }
    if get(&lines, &["bedrock", "clone-remote-port"]).is_some_and(|clones| clones != "false") {
        set(&mut lines, &["bedrock", "clone-remote-port"], "false");
    }
    set(&mut lines, &["bedrock", "signaling", "mode"], if playit { "hybrid" } else { "builtin" });
    // Finding out this home's own address and telling players: only when they come in by it.
    set(&mut lines, &["bedrock", "signaling", "stun-discovery"], if way == Way::Router { "true" } else { "false" });
    if let Way::Playit(token) = way {
        if let Some(token) = token {
            set(&mut lines, &["bedrock", "signaling", "nxs", "token"], &format!("'{}'", token.replace('\'', "")));
        }
        set(&mut lines, &["bedrock", "signaling", "nxs", "endpoint"], SIGNALING);
    }
    set(&mut lines, &["java", "auth-type"], "floodgate");
    if fresh {
        // The shape these are written in: Geyser brings older ones up to date by it.
        set(&mut lines, &["config-version"], "12");
    }
    let mut after = lines.join("\n");
    after.push('\n');
    if after == before {
        return Ok(false);
    }
    std::fs::create_dir_all(&folder)?;
    // Whole or not at all: it has a token in it.
    let arriving = folder.join("config.yml.wisp");
    std::fs::write(&arriving, after)?;
    std::fs::rename(&arriving, &path)?;
    Ok(true)
}

/// Geyser keeps who it is with playit from one start to the next, and goes on answering as an
/// older tunnel after it's replaced. Puts that aside when the token is another tunnel's, before
/// the server starts.
pub fn forget_older_tunnel(server: &HostedServer, dir: &Path) {
    let Some(folder) = config_dir(server, dir) else { return };
    let lines: Vec<String> = std::fs::read_to_string(folder.join("config.yml")).unwrap_or_default().lines().map(str::to_string).collect();
    // "pnx1.<tunnel>.<the rest>"
    let Some(token) = get(&lines, &["bedrock", "signaling", "nxs", "token"]) else { return };
    let Some(configured) = token.strip_prefix("pnx1.").and_then(|rest| rest.split('.').next()).and_then(|id| id.parse::<u64>().ok()) else { return };
    let state = folder.join("nethernet").join("provider-state").join("provider-state.json");
    let registered = std::fs::read(&state)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| value["registration"]["serviceId"].as_str().and_then(|service| service.strip_prefix("tun_")).and_then(|id| id.parse::<u64>().ok()));
    if registered.is_some_and(|registered| registered != configured) {
        let _ = std::fs::rename(&state, state.with_extension("json.before-wisp"));
    }
}

// ── Skins phones can see ──

/// The skins Wisp put with Geyser, one file name a line.
const SKINS_GIVEN: &str = "wisp-skins.txt";

/// The Geyser extension that lets phones see those skins: its source is in `geyser/`.
const EXTENSION: &[u8] = include_bytes!("../../geyser/wisp-skins.jar");

/// Puts Wisp's extension with Geyser, or takes it away, while the server is stopped. Geyser drops
/// every skin that Mojang didn't sign, and an offline player's is signed by Wisp: the extension
/// lets the ones through whose picture [`give_skin`] put there.
pub fn show_skins(server: &HostedServer, dir: &Path, on: bool) -> std::io::Result<()> {
    let Some(folder) = config_dir(server, dir).map(|folder| folder.join("extensions")) else { return Ok(()) };
    let path = folder.join("wisp-skins.jar");
    if !on {
        return if path.is_file() { std::fs::remove_file(path) } else { Ok(()) };
    }
    if std::fs::read(&path).is_ok_and(|there| there == EXTENSION) {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    std::fs::write(path, EXTENSION)
}

/// Gives Geyser the skin at `address` (one of Wisp's skin server's), so phones see it. Geyser only
/// fetches skins from Mojang's own addresses, and an offline player's is on this computer. But it
/// looks among the pictures it already has first, by the address (which it makes https) as a Java
/// UUID, and that's where this goes. It has to be there before Geyser hears of the player: one it
/// couldn't get stays blank for as long as it remembers. Says if it's new.
pub fn give_skin(server: &HostedServer, dir: &Path, address: &str, png: &[u8]) -> std::io::Result<bool> {
    let cache = config_dir(server, dir).ok_or_else(|| std::io::Error::other("this server can't take phones"))?.join("cache");
    let asked = address.strip_prefix("http://").map_or_else(|| address.to_string(), |rest| format!("https://{rest}"));
    let uuid = crate::accounts::java_uuid(asked.as_bytes());
    let name = format!("{}-{}-{}-{}-{}.png", &uuid[..8], &uuid[8..12], &uuid[12..16], &uuid[16..20], &uuid[20..]);
    let path = cache.join("images").join(&name);
    if path.is_file() {
        return Ok(false);
    }
    // Plain RGBA: Geyser paints the parts that can't be see-through solid, which would shift the
    // colours of a picture that comes with a palette.
    let mut plain = std::io::Cursor::new(Vec::new());
    image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map(|picture| image::DynamicImage::ImageRgba8(picture.to_rgba8()))
        .and_then(|picture| picture.write_to(&mut plain, image::ImageFormat::Png))
        .map_err(std::io::Error::other)?;
    std::fs::create_dir_all(cache.join("images"))?;
    // On the list first, so it's never left behind.
    let mut list = std::fs::OpenOptions::new().create(true).append(true).open(cache.join(SKINS_GIVEN))?;
    std::io::Write::write_all(&mut list, format!("{name}\n").as_bytes())?;
    let arriving = path.with_extension("wisp");
    std::fs::write(&arriving, plain.into_inner())?;
    std::fs::rename(&arriving, &path)?;
    Ok(true)
}

/// Clears out the skins given to Geyser before, while the server is stopped: their addresses
/// change each time Wisp runs.
pub fn forget_skins(server: &HostedServer, dir: &Path) {
    let Some(cache) = config_dir(server, dir).map(|folder| folder.join("cache")) else { return };
    let list = cache.join(SKINS_GIVEN);
    let Ok(names) = std::fs::read_to_string(&list) else { return };
    for name in names.lines().filter(|name| name.ends_with(".png") && !name.contains(['/', '\\', ':'])) {
        let _ = std::fs::remove_file(cache.join("images").join(name));
    }
    let _ = std::fs::remove_file(list);
}

/// Whether a line is a setting, how far in it is, and its name.
fn setting(line: &str) -> Option<(usize, &str)> {
    let content = line.trim_start();
    if content.is_empty() || content.starts_with(['#', '-']) {
        return None;
    }
    let (key, _) = content.split_once(':')?;
    Some((line.len() - content.len(), key.trim_matches(|c| c == '"' || c == '\'')))
}

/// Finds a setting by its path. `Err` is how far it got: the line of the deepest parent that's
/// there (none: not even the first), how many of the path's names that covers, and how far in
/// its children are.
fn find(lines: &[String], path: &[&str]) -> Result<usize, (Option<usize>, usize, usize)> {
    let (mut from, mut end, mut at, mut inner) = (0, lines.len(), None, 0);
    for (depth, key) in path.iter().enumerate() {
        let parent = at.and_then(|at: usize| setting(&lines[at])).map(|(indent, _)| indent);
        let children = (from..end).find_map(|line| setting(&lines[line])).map(|(indent, _)| indent).filter(|indent| parent.is_none_or(|parent| *indent > parent));
        inner = children.unwrap_or(parent.map_or(0, |parent| parent + 2));
        let Some(found) = (from..end).find(|line| setting(&lines[*line]) == Some((inner, *key))) else {
            return Err((at, depth, inner));
        };
        at = Some(found);
        from = found + 1;
        end = (from..end).find(|line| setting(&lines[*line]).is_some_and(|(indent, _)| indent <= inner)).unwrap_or(end);
    }
    at.ok_or((None, 0, inner))
}

fn get<'a>(lines: &'a [String], path: &[&str]) -> Option<&'a str> {
    let line = &lines[find(lines, path).ok()?];
    let value = line.split_once(':')?.1.trim();
    let value = match value.chars().next() {
        Some(quote @ ('\'' | '"')) => value[1..].split(quote).next().unwrap_or_default(),
        _ => value.split(" #").next().unwrap_or_default().trim(),
    };
    Some(value)
}

fn set(lines: &mut Vec<String>, path: &[&str], value: &str) {
    match find(lines, path) {
        Ok(at) => {
            let (indent, _) = setting(&lines[at]).unwrap_or_default();
            let line = format!("{}{}: {value}", " ".repeat(indent), path[path.len() - 1]);
            lines[at] = line;
        }
        Err((parent, covered, inner)) => {
            let missing = path[covered..].iter().enumerate().map(|(deeper, key)| {
                let last = covered + deeper + 1 == path.len();
                format!("{}{key}:{}", " ".repeat(inner + deeper * 2), if last { format!(" {value}") } else { String::new() })
            });
            // Right under its parent, or at the end when it has none.
            let at = match parent {
                Some(parent) => {
                    // "nxs: {}" can't take lines under it.
                    let (indent, key) = setting(&lines[parent]).unwrap_or_default();
                    lines[parent] = format!("{}{key}:", " ".repeat(indent));
                    parent + 1
                }
                None => lines.len(),
            };
            let missing: Vec<String> = missing.collect();
            lines.splice(at..at, missing);
        }
    }
}

// ── What Geyser says as it runs ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// Phones on the same network can join.
    Ready,
    /// playit answers for it: phones from anywhere can.
    Registered,
    /// playit didn't take it.
    NotRegistered,
    /// The server turned it off as it started: it doesn't run on this version.
    Broken,
}

/// Reads a console line for what Geyser says about phones (and not a player typing the same).
pub fn read_line(line: &str) -> Option<Said> {
    let message = line.split_once("]: ").map_or(line, |(_, message)| message).trim();
    let message = message.strip_prefix("[Geyser-Spigot] ").unwrap_or(message);
    if message.starts_with("Done (") && message.contains("/geyser help") {
        Some(Said::Ready)
    } else if message.starts_with("Registered with the external signaling service") {
        Some(Said::Registered)
    } else if message.starts_with("Could not register with the external signaling service") {
        Some(Said::NotRegistered)
    } else if message.starts_with("Error occurred while enabling Geyser-Spigot ") {
        Some(Said::Broken)
    } else {
        None
    }
}

// ── The code to scan ──

/// A code to scan: a square of dark and light, `size` across, as an SVG path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Code {
    pub size: i32,
    pub path: String,
}

/// The link that adds a server to Minecraft on a phone, by the server's name.
pub fn join_link(name: &str, host: &str, port: u16) -> String {
    let plain: String = name.chars().filter(|c| c.is_alphanumeric() || " -_'".contains(*c)).take(32).collect();
    let name = if plain.trim().is_empty() { "Minecraft".to_string() } else { crate::url_encode(plain.trim()) };
    format!("minecraft://?addExternalServer={name}|{host}:{port}")
}

/// The link that joins a server straight away. It's what iPhones and iPads need: Minecraft there
/// opens the other link and then adds nothing (Mojang's bug MCPE-244672).
pub fn play_link(host: &str, port: u16) -> String {
    format!("minecraft://connect?serverUrl={host}&serverPort={port}")
}

pub fn code(text: &str) -> Option<Code> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    let mut path = String::new();
    for y in 0..qr.size() {
        let mut x = 0;
        while x < qr.size() {
            let start = x;
            while x < qr.size() && qr.get_module(x, y) {
                x += 1;
            }
            if x > start {
                path.push_str(&format!("M{start} {y}h{}v1h-{}z", x - start, x - start));
            }
            x += 1;
        }
    }
    Some(Code { size: qr.size(), path })
}

#[cfg(test)]
mod tests {
    use super::super::software::Software;
    use super::*;

    fn server(software: Option<Software>, loader: Loader) -> HostedServer {
        HostedServer { software, loader, ..crate::hosting::pack::tests_server() }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-phones-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn says_which_servers_can() {
        assert_eq!(cannot(&server(Some(Software::Paper), Loader::Vanilla)), None);
        assert_eq!(cannot(&server(None, Loader::Fabric)), None);
        assert!(cannot(&server(None, Loader::Vanilla)).unwrap().contains("Paper"));
        let old = |version: &str| HostedServer { game_version: version.into(), ..server(Some(Software::Paper), Loader::Vanilla) };
        assert!(cannot(&old("1.20.4")).unwrap().contains("1.20.5"));
        assert_eq!(cannot(&old("1.20.5")), None);
        assert!(cannot(&server(None, Loader::Forge)).unwrap().contains("Forge"));
        assert_eq!(pick_port(&[19132, 19133]), 19134);
    }

    #[test]
    fn writes_what_geyser_needs_before_it_ever_ran() {
        let dir = temp("fresh");
        let paper = server(Some(Software::Paper), Loader::Vanilla);
        assert!(write_config(&paper, &dir, 19140, Way::Playit(Some("pnx1.7.secret"))).unwrap());
        let text = std::fs::read_to_string(dir.join("plugins/Geyser-Spigot/config.yml")).unwrap();
        assert_eq!(
            text,
            "bedrock:\n  signaling:\n    nxs:\n      endpoint: https://nethernet.playit.gg\n      token: 'pnx1.7.secret'\n    stun-discovery: false\n    mode: hybrid\n  transport: nethernet\n  port: 19140\njava:\n  auth-type: floodgate\nconfig-version: 12\n"
        );
        assert!(!write_config(&paper, &dir, 19140, Way::Playit(None)).unwrap(), "the token there stays");
        assert!(write_config(&paper, &dir, 19140, Way::Here).unwrap());
        let text = std::fs::read_to_string(dir.join("plugins/Geyser-Spigot/config.yml")).unwrap();
        assert!(text.contains("mode: builtin") && text.contains("stun-discovery: false"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keeps_every_other_setting() {
        let dir = temp("theirs");
        let fabric = server(None, Loader::Fabric);
        let folder = dir.join("config/Geyser-Fabric");
        std::fs::create_dir_all(&folder).unwrap();
        let theirs = "# Geyser\nbedrock:\n    # The port\n    address: 0.0.0.0\n    port: 19132\n    transport: both # old and new\n    webrtc-port: 19133\n    signaling:\n        mode: builtin\n        advertise-addresses: []\n        nxs: {}\njava:\n    auth-type: online\n    forward-hostname: false\nmotd:\n    # port: not this one\n    primary-motd: 'Hi: there'\nport: 1\n";
        std::fs::write(folder.join("config.yml"), theirs).unwrap();
        write_config(&fabric, &dir, 19150, Way::Playit(Some("pnx1.9.t"))).unwrap();
        let text = std::fs::read_to_string(folder.join("config.yml")).unwrap();
        for kept in ["# Geyser\n", "    # The port\n", "    address: 0.0.0.0\n", "        advertise-addresses: []\n", "    forward-hostname: false\n", "    # port: not this one\n    primary-motd: 'Hi: there'\nport: 1\n"] {
            assert!(text.contains(kept), "{kept:?} in {text}");
        }
        for now in ["    port: 19150\n", "    transport: nethernet\n", "    webrtc-port: 0\n", "        mode: hybrid\n", "        nxs:\n          endpoint: https://nethernet.playit.gg\n          token: 'pnx1.9.t'\n", "    auth-type: floodgate\n"] {
            assert!(text.contains(now), "{now:?} in {text}");
        }
        assert!(!text.contains("config-version"), "theirs says its own");
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        assert_eq!(get(&lines, &["bedrock", "signaling", "nxs", "token"]), Some("pnx1.9.t"));
        assert_eq!(get(&lines, &["motd", "primary-motd"]), Some("Hi: there"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_new_tunnel_isnt_answered_as_the_old_one() {
        let dir = temp("older");
        let paper = server(Some(Software::Paper), Loader::Vanilla);
        write_config(&paper, &dir, 19132, Way::Playit(Some("pnx1.7.secret"))).unwrap();
        let state = dir.join("plugins/Geyser-Spigot/nethernet/provider-state/provider-state.json");
        std::fs::create_dir_all(state.parent().unwrap()).unwrap();
        std::fs::write(&state, r#"{"registration":{"serviceId":"tun_7"}}"#).unwrap();
        forget_older_tunnel(&paper, &dir);
        assert!(state.is_file(), "the same tunnel");
        std::fs::write(&state, r#"{"registration":{"serviceId":"tun_3"}}"#).unwrap();
        forget_older_tunnel(&paper, &dir);
        assert!(!state.is_file(), "another tunnel's");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_skin_is_where_geyser_looks() {
        let dir = temp("skins");
        let paper = server(Some(Software::Paper), Loader::Vanilla);
        let mut picture = image::RgbaImage::new(64, 64);
        picture.put_pixel(9, 9, image::Rgba([200, 60, 40, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        assert!(give_skin(&paper, &dir, "http://127.0.0.1:51234/textures/abc/def", &png).unwrap());
        assert!(!give_skin(&paper, &dir, "http://127.0.0.1:51234/textures/abc/def", &png).unwrap(), "it's there");
        // UUID.nameUUIDFromBytes("https://127.0.0.1:51234/textures/abc/def".getBytes()), from Java.
        let images = dir.join("plugins/Geyser-Spigot/cache/images");
        let theirs = images.join("40c6485f-89cc-39a4-8921-65d53b394381.png");
        assert_eq!(image::open(&theirs).unwrap().to_rgba8(), picture);
        assert!(give_skin(&paper, &dir, "http://127.0.0.1:51234/textures/abc/other", b"not a picture").is_err());
        // And Geyser is let use it, until phones are turned off.
        let extension = dir.join("plugins/Geyser-Spigot/extensions/wisp-skins.jar");
        show_skins(&paper, &dir, true).unwrap();
        assert!(std::fs::read(&extension).unwrap().starts_with(b"PK"));
        show_skins(&paper, &dir, false).unwrap();
        assert!(!extension.exists());
        // Only Wisp's own go.
        std::fs::write(images.join("geysers.png"), "theirs").unwrap();
        forget_skins(&paper, &dir);
        assert!(!theirs.exists() && images.join("geysers.png").is_file());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn phones_can_talk_while_they_can_join() {
        let dir = temp("talk");
        std::fs::write(dir.join("server.properties"), "motd=Hi\nenforce-secure-profile=true\n").unwrap();
        let mut phones = Phones::default();
        let signed = || Properties::read(&dir).get("enforce-secure-profile").map(str::to_string);
        let_them_talk(&dir, &mut phones, true).unwrap();
        assert_eq!((signed().as_deref(), phones.signed_chat), (Some("false"), true));
        let_them_talk(&dir, &mut phones, true).unwrap();
        let_them_talk(&dir, &mut phones, false).unwrap();
        assert_eq!((signed().as_deref(), phones.signed_chat), (Some("true"), false));
        // One that never insisted isn't made to.
        Properties::parse("enforce-secure-profile=false\n").write(&dir).unwrap();
        let_them_talk(&dir, &mut phones, true).unwrap();
        let_them_talk(&dir, &mut phones, false).unwrap();
        assert_eq!(signed().as_deref(), Some("false"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hears_geyser_and_not_a_player() {
        assert_eq!(read_line("[17:29:32 INFO]: [Geyser-Spigot] Done (2.531s)! Run /geyser help for help!"), Some(Said::Ready));
        assert_eq!(read_line("[17:29:13] [Server thread/INFO]: Done (2.538s)! Run /geyser help for help!"), Some(Said::Ready));
        assert_eq!(read_line("[17:29:13] [nethernet-provider/ERROR]: Could not register with the external signaling service"), Some(Said::NotRegistered));
        assert_eq!(read_line("[11:31:08] [Server thread/ERROR]: Error occurred while enabling Geyser-Spigot v2.12.2-SNAPSHOT (Is it up to date?)"), Some(Said::Broken));
        assert_eq!(read_line("[17:29:13 INFO]: [Geyser-Spigot] Registered with the external signaling service as tun_7"), Some(Said::Registered));
        assert_eq!(read_line(r#"[17:29:13 INFO]: Done (18.796s)! For help, type "help""#), None);
        assert_eq!(read_line("[17:29:13 INFO]: <Steve> Could not register with the external signaling service"), None);
    }

    #[test]
    fn sees_which_mods_add_things() {
        let dir = temp("adds");
        let jar = |name: &str, entry: &str| {
            let path = dir.join(name);
            let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            writer.start_file(entry, zip::write::SimpleFileOptions::default()).unwrap();
            writer.finish().unwrap();
            path
        };
        assert!(adds_things(&jar("create.jar", "assets/create/blockstates/cogwheel.json")));
        assert!(adds_things(&jar("food.jar", "assets/food/items/pie.json")));
        assert!(!adds_things(&jar("lithium.jar", "lithium.mixins.json")));
        assert!(!adds_things(&jar("looks.jar", "assets/minecraft/blockstates/stone.json")), "changing the game's own isn't adding");
        assert!(!adds_things(&jar("voice.jar", "assets/voicechat/textures/icon.png")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn says_what_phones_need() {
        let versions = Versions { geysers: "26.3".into(), fabric: vec!["26.3".into()], neoforge: vec![] };
        let on = |software, loader, version: &str| HostedServer { game_version: version.into(), ..server(software, loader) };
        let fabric = on(None, Loader::Fabric, "26.3");
        assert!(fits(&fabric, &versions) && needs(&fabric, Some(&versions)).contains("26.3 for now"));
        let newer = on(None, Loader::Fabric, "26.4.1");
        assert!(!fits(&newer, &versions));
        let why = needs(&newer, Some(&versions));
        assert!(why.contains("26.3") && why.contains("26.4.1") && why.contains("Paper"), "{why}");
        assert!(!fits(&on(None, Loader::NeoForge, "26.3"), &versions), "no build for it");
        for version in ["1.20.6", "1.21.11", "26.3", "26.3.1"] {
            assert!(fits(&on(Some(Software::Paper), Loader::Vanilla, version), &versions), "{version}");
        }
        // Geyser stops as it starts there, until it's on that version itself.
        let ahead = on(Some(Software::Purpur), Loader::Vanilla, "26.4.1");
        assert!(!fits(&ahead, &versions));
        let why = needs(&ahead, Some(&versions));
        assert!(why.contains("Purpur") && why.contains("1.20.5 to 26.3") && why.contains("26.4.1"), "{why}");
        assert!(fits(&ahead, &Versions { geysers: "26.4".into(), ..versions }));
    }

    #[test]
    fn makes_a_code_to_scan() {
        assert_eq!(play_link("malls.tun.ply.gg", 19132), "minecraft://connect?serverUrl=malls.tun.ply.gg&serverPort=19132");
        let link = join_link("Tess' Server: §lbig|one", "malls.tun.ply.gg", 19132);
        assert_eq!(link, "minecraft://?addExternalServer=Tess%27%20Server%20lbigone|malls.tun.ply.gg:19132");
        let code = code(&link).unwrap();
        assert!(code.size >= 33 && code.path.starts_with("M0 0h7v1h-7z"), "the corner square first: {} {}", code.size, &code.path[..24]);
    }
}
