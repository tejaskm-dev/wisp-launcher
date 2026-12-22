//! Whether a server's own mutes silence a player. Minecraft has none of its own; plugins and mods do.
//!
//! Each keeps them its own way, mostly in a database. Wisp reads the two most used ones that write
//! plain files (EssentialsX and FTB Essentials). For any other that can mute, it can't tell, and
//! says so: someone muted must not get around it by writing from Wisp.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use crate::accounts::offline_uuid;
use crate::hosting::players::dashed;
use crate::hosting::properties::Properties;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Mute {
    #[default]
    None,
    /// Muted, until then (Unix milliseconds) or for good.
    Muted { until: Option<i64> },
    /// This plugin or mod (its name) may mute players in a way Wisp can't read, so Wisp can't tell.
    CantTell { by: String },
}

/// Plugins and mods that mute players but don't show it in what `from_jar` looks at, by their name
/// or id in small letters and digits.
const KNOWN: [&str; 18] = [
    "advancedban", "advancedbanx", "banhammer", "banmanager", "carbonchat", "chatcontrol", "chatcontrolpro", "chatcontrolred", "cmi", "libertybans", "litebans", "litebanx", "maxbans", "maxbansplus", "neobans", "neoessentials", "staffsee", "venturechat",
];
/// Commands only something that mutes players has.
const COMMANDS: [&str; 8] = ["mute", "tempmute", "tmute", "permmute", "muteip", "mute-ip", "ipmute", "shadowmute"];
/// What programmers call the class behind such a command, in small letters.
const CLASSES: [&str; 7] = ["mutecommand", "commandmute", "mutecmd", "cmdmute", "tempmutecommand", "commandtempmute", "tempmutecmd"];
const MAX_METADATA: u64 = 256 * 1024;
/// How many of EssentialsX's players to look through for a name before giving up.
const MAX_PLAYERS: usize = 2000;

/// Something installed that can mute players.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Muter {
    Essentials,
    FtbEssentials,
    /// One Wisp can't read, by its name.
    Other(String),
}

/// Reads a server's folder for a mute on this player.
pub fn read(server_dir: &Path, player: &str, uuid: Option<&str>, now: i64) -> Mute {
    let muters = installed(server_dir);
    if muters.is_empty() {
        return Mute::None;
    }
    let ids = Ids::of(server_dir, player, uuid);
    let mut answer = Mute::None;
    for muter in muters {
        let found = match muter {
            Muter::Essentials => essentials(server_dir, player, &ids, now).unwrap_or(Mute::CantTell { by: "EssentialsX".into() }),
            Muter::FtbEssentials => ftb_essentials(server_dir, &ids, now).unwrap_or(Mute::CantTell { by: "FTB Essentials".into() }),
            Muter::Other(by) => Mute::CantTell { by },
        };
        match found {
            Mute::Muted { .. } => return found,
            Mute::CantTell { .. } if answer == Mute::None => answer = found,
            _ => {}
        }
    }
    answer
}

// ── What's installed ──

/// What a jar was last seen to be, so hundreds of mods aren't opened for every message.
type Seen = (u64, Option<SystemTime>, Option<Muter>);
static JARS: LazyLock<Mutex<HashMap<PathBuf, Seen>>> = LazyLock::new(Default::default);

/// The plugins and mods that can mute, going by their jars. A folder a plugin left behind doesn't
/// count, nor does one that's turned off (its file then ends in ".disabled").
fn installed(server_dir: &Path) -> Vec<Muter> {
    let mut jars = JARS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut found = Vec::new();
    for folder in ["plugins", "mods"] {
        for entry in std::fs::read_dir(server_dir.join(folder)).into_iter().flatten().flatten() {
            let path = entry.path();
            // Not the entry's own metadata: a jar can be a link to one kept elsewhere.
            let Some(metadata) = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("jar")).then(|| std::fs::metadata(&path).ok()).flatten().filter(std::fs::Metadata::is_file) else {
                continue;
            };
            let (size, changed) = (metadata.len(), metadata.modified().ok());
            let muter = match jars.get(&path) {
                Some((known_size, known_changed, muter)) if (*known_size, *known_changed) == (size, changed) => muter.clone(),
                _ => {
                    let muter = from_jar(&path, folder == "plugins");
                    jars.insert(path, (size, changed, muter.clone()));
                    muter
                }
            };
            found.extend(muter);
        }
    }
    found
}

/// What a jar can do about mutes: known by its name, by the commands it declares, or by the class
/// behind one (mods and newer plugins don't declare theirs). None when it can't, or can't be
/// opened (then the server can't load it either).
fn from_jar(path: &Path, plugin: bool) -> Option<Muter> {
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(path).ok()?)).ok()?;
    let mut text = |name: &str| {
        let mut bytes = Vec::new();
        archive.by_name(name).ok()?.take(MAX_METADATA).read_to_end(&mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string())
    };
    let (mut id, mut name, mut commands) = (String::new(), String::new(), Vec::new());
    if plugin {
        for file in ["paper-plugin.yml", "plugin.yml"] {
            if let Some(text) = text(file) {
                if name.is_empty() {
                    name = top_level(&text, "name").unwrap_or_default().to_string();
                }
                commands.extend(commands_in(&text));
            }
        }
        id.clone_from(&name);
    } else if let Some(json) = ["fabric.mod.json", "quilt.mod.json"].iter().find_map(|file| text(file)) {
        let json: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
        let about = json.get("quilt_loader").unwrap_or(&json);
        id = about["id"].as_str().unwrap_or_default().to_string();
        name = json["name"].as_str().or(about["metadata"]["name"].as_str()).unwrap_or_default().to_string();
    } else if let Some(toml) = ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"].iter().find_map(|file| text(file)) {
        let toml: Option<toml::Table> = toml::from_str(&toml).ok();
        let about = toml.as_ref().and_then(|toml| toml.get("mods")?.as_array()?.first());
        let field = |key: &str| about.and_then(|about| about.get(key)?.as_str()).unwrap_or_default().to_string();
        (id, name) = (field("modId"), field("displayName"));
    }
    let plain = |text: &str| text.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    match (plugin, plain(&id).as_str()) {
        (true, "essentials") => return Some(Muter::Essentials),
        (false, "ftbessentials") => return Some(Muter::FtbEssentials),
        _ => {}
    }
    let known = [&id, &name].iter().any(|name| KNOWN.contains(&plain(name).as_str()));
    // Muting someone's voice chat leaves them free to write.
    let voice = ["voice", "svc"].iter().any(|part| plain(&id).contains(part) || plain(&name).contains(part));
    let class = || {
        archive.file_names().filter_map(Result::ok).any(|file| {
            let class = file.rsplit('/').next().and_then(|file| file.strip_suffix(".class")).map(str::to_ascii_lowercase);
            class.is_some_and(|class| CLASSES.contains(&class.as_str()))
        })
    };
    if !known && (voice || !(commands.iter().any(|command| COMMANDS.contains(&command.as_str())) || class())) {
        return None;
    }
    let shown = [name, id, path.file_stem().unwrap_or_default().to_string_lossy().into_owned()].into_iter().find(|name| !name.trim().is_empty()).unwrap_or_default();
    Some(Muter::Other(shown.trim().chars().filter(|c| !c.is_control()).take(48).collect()))
}

/// The value of a key at the left edge of a YAML file. Whatever players can put in such a file
/// (nicknames, mail) is indented when it takes several lines, so it can't pass for one.
fn top_level<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| Some(unquoted(line.strip_prefix(key)?.trim_start().strip_prefix(':')?)))
}

fn unquoted(text: &str) -> &str {
    text.trim().trim_matches(['"', '\''])
}

/// The lines under a key at the left edge of a YAML file.
fn block<'a>(text: &'a str, key: &str) -> impl Iterator<Item = &'a str> {
    let mut lines = text.lines();
    let _ = lines.find(|line| line.strip_prefix(key).is_some_and(|rest| rest.trim() == ":"));
    lines.filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#')).take_while(|line| line.starts_with([' ', '\t']))
}

/// The commands a plugin.yml declares, other names for them included.
fn commands_in(text: &str) -> Vec<String> {
    let mut commands = Vec::new();
    let mut depth = None;
    let mut in_aliases = false;
    for line in block(text, "commands") {
        let trimmed = line.trim();
        let indent = line.len() - line.trim_start().len();
        if indent == *depth.get_or_insert(indent) {
            in_aliases = false;
            commands.extend(trimmed.split_once(':').map(|(name, _)| unquoted(name)));
        } else if let Some(names) = trimmed.strip_prefix("aliases:") {
            in_aliases = true;
            commands.extend(names.trim().trim_matches(['[', ']']).split(',').map(unquoted));
        } else if let Some(name) = trimmed.strip_prefix("- ").filter(|_| in_aliases) {
            commands.push(unquoted(name));
        } else {
            in_aliases = false;
        }
    }
    commands.into_iter().filter(|name| !name.is_empty()).map(str::to_ascii_lowercase).collect()
}

// ── Whose mute it is ──

/// The UUIDs a player's data can be filed under.
struct Ids {
    /// Theirs on this server for certain.
    sure: Vec<String>,
    /// The ones made from their name, on a server where players have Mojang's: filed under these
    /// only if it ran without Mojang's check once.
    maybe: Vec<String>,
}

impl Ids {
    fn of(server_dir: &Path, player: &str, uuid: Option<&str>) -> Self {
        let mut sure: Vec<String> = uuid.map(dashed).into_iter().collect();
        // The server's own note of who it saw.
        let cache: Vec<serde_json::Value> = std::fs::read(server_dir.join("usercache.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        sure.extend(cache.iter().filter(|entry| entry["name"].as_str().is_some_and(|name| name.eq_ignore_ascii_case(player))).filter_map(|entry| entry["uuid"].as_str()).map(dashed));
        // Commands look names up in small letters, which without Mojang's check makes another UUID.
        let mut maybe = vec![dashed(&offline_uuid(player)), dashed(&offline_uuid(&player.to_lowercase()))];
        if Properties::read(server_dir).get("online-mode").is_some_and(|value| value.trim() == "false") {
            sure.append(&mut maybe);
        }
        // They name files.
        sure.retain(|id| id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
        Self { sure, maybe }
    }

    fn all(&self) -> impl Iterator<Item = &String> {
        self.sure.iter().chain(&self.maybe)
    }
}

/// A file's text; None when it isn't there.
fn text_of(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn until(until: Option<i64>, now: i64) -> Mute {
    match until.filter(|until| *until > 0) {
        Some(until) if until <= now => Mute::None,
        until => Mute::Muted { until },
    }
}

// ── EssentialsX ──

/// EssentialsX keeps each player in `userdata/<uuid>.yml`, written as soon as something changes:
/// `muted`, and `timestamps: mute:` for when it ends (0: never).
fn essentials(server_dir: &Path, player: &str, ids: &Ids, now: i64) -> std::io::Result<Mute> {
    let userdata = server_dir.join("plugins").join("Essentials").join("userdata");
    let mut found = false;
    let plain_name = player.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    // Files from before UUIDs are named after the player, until EssentialsX turns them over.
    let names = [player.to_string(), player.to_lowercase()].into_iter().filter(|_| plain_name);
    for (file, sure) in ids.sure.iter().map(|id| (id.clone(), true)).chain(ids.maybe.iter().cloned().chain(names).map(|name| (name, false))) {
        if let Some(text) = text_of(&userdata.join(format!("{file}.yml")))? {
            let mute = essentials_mute(&text, now);
            if mute != Mute::None {
                return Ok(mute);
            }
            found |= sure;
        }
    }
    if found {
        return Ok(Mute::None);
    }
    // Their UUID isn't known: they're the one last seen under this name.
    let files = match std::fs::read_dir(&userdata) {
        Ok(files) => files,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Mute::None),
        Err(error) => return Err(error),
    };
    for (index, file) in files.enumerate() {
        if index >= MAX_PLAYERS {
            return Err(std::io::Error::other("too many players to look through"));
        }
        let path = file?.path();
        if path.extension().is_none_or(|extension| extension != "yml") {
            continue;
        }
        if let Some(text) = text_of(&path)?
            && top_level(&text, "last-account-name").is_some_and(|name| name.eq_ignore_ascii_case(player))
        {
            let mute = essentials_mute(&text, now);
            if mute != Mute::None {
                return Ok(mute);
            }
        }
    }
    Ok(Mute::None)
}

fn essentials_mute(text: &str, now: i64) -> Mute {
    if top_level(text, "muted") != Some("true") {
        return Mute::None;
    }
    until(block(text, "timestamps").find_map(|line| line.trim().strip_prefix("mute:")?.trim().parse().ok()), now)
}

// ── FTB Essentials ──

/// FTB Essentials keeps players in the world's folder, in `ftbessentials/playerdata/<uuid>`, and
/// when their mutes end in `ftbessentials/data`: JSON5 now, SNBT before Minecraft 26. It writes
/// them when the world saves (every five minutes, and as a player leaves), so Wisp hears of a mute
/// that much later than the game does.
fn ftb_essentials(server_dir: &Path, ids: &Ids, now: i64) -> std::io::Result<Mute> {
    let properties = Properties::read(server_dir);
    let world = properties.get("level-name").map(str::trim).filter(|name| !name.is_empty()).unwrap_or(crate::hosting::world::WORLD);
    let data = server_dir.join(world).join("ftbessentials");
    let read = |file: &str| -> std::io::Result<Option<String>> {
        Ok(match text_of(&data.join(format!("{file}.json5")))? {
            Some(text) => Some(text),
            None => text_of(&data.join(format!("{file}.snbt")))?,
        })
    };
    for id in ids.all() {
        let Some(text) = read(&format!("playerdata/{id}"))? else {
            continue;
        };
        // Any of them: a nickname can hold "muted: false" too.
        if values(&text, "muted").any(|value| matches!(value, "true" | "1b")) {
            let ends = read("data")?.and_then(|text| values(&text, id).find_map(|value| value.trim_end_matches(['L', 'l']).parse().ok()));
            let mute = until(ends, now);
            if mute != Mute::None {
                return Ok(mute);
            }
        }
    }
    Ok(Mute::None)
}

/// The plain values of a key wherever it is in JSON5 or SNBT, quoted or not.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    text.match_indices(key).filter_map(move |(at, _)| {
        if text[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-') {
            return None;
        }
        let value = text[at + key.len()..].trim_start_matches(['"', '\'']).trim_start().strip_prefix(':')?.trim_start();
        Some(&value[..value.find(|c: char| !c.is_alphanumeric()).unwrap_or(value.len())])
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    const NOW: i64 = 1_790_000_000_000;
    const MOJANG: &str = "069a79f4-44e9-4726-a5be-fca90e38aaf5";

    fn server(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-mutes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(dir: &Path, file: &str, text: &str) {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn jar(dir: &Path, file: &str, entries: &[(&str, &str)]) {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, text) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn essentials_jar(dir: &Path) {
        jar(dir, "plugins/EssentialsX-2.22.0.jar", &[("plugin.yml", "name: Essentials\nmain: com.earth2me.essentials.Essentials\ncommands:\n  mute:\n    description: Mutes or unmutes a player.\n"), ("com/earth2me/essentials/commands/Commandmute.class", "")]);
    }

    /// A player as EssentialsX writes them.
    fn userdata(name: &str, muted: bool, until: i64) -> String {
        format!("last-account-name: {name}\nnickname: 'x\n\n  muted: false\n\n  y'\nmuted: {muted}\nmute-reason: spam\nmoney: '0'\ntimestamps:\n  lastteleport: 0\n  mute: {until}\n  jail: 17\nip-address: 127.0.0.1\n")
    }

    fn muted(until: Option<i64>) -> Mute {
        Mute::Muted { until }
    }

    fn cant_tell(by: &str) -> Mute {
        Mute::CantTell { by: by.into() }
    }

    #[test]
    fn essentialsx_mutes_are_read_with_when_they_end() {
        let dir = server("essentials");
        essentials_jar(&dir);
        put(&dir, "server.properties", "online-mode=false\n");
        let file = format!("plugins/Essentials/userdata/{}.yml", dashed(&offline_uuid("Alex")));
        for (is_muted, until, expected) in [(true, 0, muted(None)), (true, NOW + 5, muted(Some(NOW + 5))), (true, NOW - 5, Mute::None), (false, 0, Mute::None), (false, NOW + 5, Mute::None)] {
            put(&dir, &file, &userdata("Alex", is_muted, until));
            assert_eq!(read(&dir, "Alex", None, NOW), expected, "{is_muted} until {until}");
        }
        put(&dir, &file, &userdata("Alex", true, 0));
        assert_eq!(read(&dir, "Bob", None, NOW), Mute::None);
        // A mute without its end (or one that makes no sense) is a mute.
        put(&dir, &file, "muted: true\r\ntimestamps:\r\n  mute: soon\r\n");
        assert_eq!(read(&dir, "Alex", None, NOW), muted(None));
        // Nobody joined yet.
        std::fs::remove_dir_all(dir.join("plugins/Essentials")).unwrap();
        assert_eq!(read(&dir, "Alex", None, NOW), Mute::None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn essentialsx_players_are_found_whichever_way_theyre_filed() {
        // The file, its text, who's asked about, with which UUID, and what else the server has.
        let mute = |name: &str| userdata(name, true, 0);
        let offline = |name: &str| dashed(&offline_uuid(name));
        let cache = format!(r#"[{{"name":"Alex","uuid":"{MOJANG}","expiresOn":"2027-01-01 00:00:00 +0000"}}]"#);
        let table: Vec<(&str, String, String, Option<&str>, &str, &str)> = vec![
            ("the UUID given, without dashes", MOJANG.into(), mute("Alex"), Some("069a79f444e94726a5befca90e38aaf5"), "true", ""),
            ("the server's note of who it saw", MOJANG.into(), mute("Renamed"), None, "true", &cache),
            ("only the name in the file", MOJANG.into(), mute("alex"), None, "true", ""),
            ("made from the name", offline("Alex"), mute("Alex"), None, "false", ""),
            ("made from the name in small letters", offline("alex"), mute("alex"), None, "false", ""),
            ("made from the name, before the server checked names", offline("Alex"), mute("Alex"), None, "true", ""),
            ("named after the player", "alex".into(), mute("Alex"), None, "false", ""),
        ];
        for (which, file, text, uuid, online, cache) in table {
            let dir = server("filed");
            essentials_jar(&dir);
            put(&dir, "server.properties", &format!("online-mode={online}\n"));
            put(&dir, "usercache.json", cache);
            put(&dir, &format!("plugins/Essentials/userdata/{file}.yml"), &text);
            put(&dir, "plugins/Essentials/userdata/853c80ef-3c37-49fd-aa49-938b674adae6.yml", &userdata("Bob", false, 0));
            assert_eq!(read(&dir, "Alex", uuid, NOW), muted(None), "{which}");
            assert_eq!(read(&dir, "Bob", None, NOW), Mute::None, "{which}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cant_be_read_isnt_taken_for_no_mute() {
        let dir = server("unreadable");
        essentials_jar(&dir);
        // A folder where the player's file should be can't be read as one.
        std::fs::create_dir_all(dir.join(format!("plugins/Essentials/userdata/{MOJANG}.yml"))).unwrap();
        assert_eq!(read(&dir, "Alex", Some(MOJANG), NOW), cant_tell("EssentialsX"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ftb_essentials_mutes_are_read_from_the_world() {
        // Minecraft 26's files, and the ones before.
        let json = |is_muted: bool| format!("{{\n  \"muted\": {is_muted},\n  \"fly\": false,\n  \"nick\": \"x\"\n}}");
        let snbt = |is_muted: bool| format!("{{\n\tfly: false\n\tgod: false\n\tnick: \"muted: false\"\n\tmuted: {is_muted}\n}}\n");
        for (extension, player, ends) in [("json5", &json as &dyn Fn(bool) -> String, format!("{{\"warps\":{{}},\"mute_timeouts\":{{\"{MOJANG}\":{}}}}}", NOW + 5)), ("snbt", &snbt, format!("{{\n\tmute_timeouts: {{\n\t\t\"{MOJANG}\": {}L\n\t}}\n}}\n", NOW + 5))] {
            let dir = server("ftb");
            jar(&dir, "mods/ftb-essentials-neoforge.jar", &[("META-INF/neoforge.mods.toml", "modLoader = \"javafml\"\n[[mods]]\nmodId = \"ftbessentials\"\ndisplayName = \"FTB Essentials\"\n"), ("dev/ftb/mods/ftbessentials/commands/impl/chat/MuteCommand.class", "")]);
            put(&dir, "server.properties", "level-name=isles\n");
            let ask = |now| read(&dir, "Alex", Some(MOJANG), now);
            assert_eq!(ask(NOW), Mute::None, "never been on");
            let file = format!("isles/ftbessentials/playerdata/{MOJANG}.{extension}");
            put(&dir, &file, &player(false));
            assert_eq!(ask(NOW), Mute::None);
            put(&dir, &file, &player(true));
            assert_eq!(ask(NOW), muted(None), "{extension}");
            put(&dir, &format!("isles/ftbessentials/data.{extension}"), &ends);
            assert_eq!(ask(NOW), muted(Some(NOW + 5)), "{extension}");
            assert_eq!(ask(NOW + 5), Mute::None, "it's over, though the file doesn't say so yet");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn whatever_else_can_mute_is_told_by_its_jar() {
        let fabric = |id: &str, name: &str| format!(r#"{{"schemaVersion":1,"id":"{id}","name":"{name}"}}"#);
        let table: Vec<(&str, Vec<(&str, String)>, Option<&str>)> = vec![
            ("plugins/a.jar", vec![("plugin.yml", "name: LiteBans\nversion: 2".into())], Some("LiteBans")),
            ("plugins/a.jar", vec![("plugin.yml", "name: 'CMI'\n".into())], Some("CMI")),
            ("plugins/a.jar", vec![("plugin.yml", "name: CMILib\n".into())], None),
            ("plugins/a.jar", vec![("paper-plugin.yml", "name: LibertyBans\n".into())], Some("LibertyBans")),
            // Not known by name, but it declares the command, or another name for it.
            ("plugins/a.jar", vec![("plugin.yml", "name: TownGuard\ncommands:\n\n  # Keeps the peace.\n  guard:\n    description: Help\n  Mute:\n    description: Hush\npermissions:\n  x: {}\n".into())], Some("TownGuard")),
            ("plugins/a.jar", vec![("plugin.yml", "name: Hush\ncommands:\n  hush:\n    aliases: [silence, \"mute\"]\n".into())], Some("Hush")),
            ("plugins/a.jar", vec![("plugin.yml", "name: Hush\ncommands:\n    hush:\n        aliases:\n        - quiet\n        - tempmute\n".into())], Some("Hush")),
            // The word somewhere else means nothing.
            ("plugins/a.jar", vec![("plugin.yml", "name: Bells\ndescription: mute\ncommands:\n  bells:\n    usage: |\n      mute: stops them\n    permission: bells.mute\npermissions:\n  mute:\n    default: op\n".into())], None),
            // Mods and newer plugins declare no commands; the class behind it is there.
            ("mods/a.jar", vec![("fabric.mod.json", fabric("solstice", "Solstice")), ("me/alexdevs/solstice/modules/mute/commands/MuteCommand.class", String::new())], Some("Solstice")),
            ("plugins/a.jar", vec![("paper-plugin.yml", "name: zEssentials\n".into()), ("fr/maxlego08/essentials/commands/commands/sanction/CommandMute.class", String::new())], Some("zEssentials")),
            ("mods/a.jar", vec![("fabric.mod.json", fabric("banhammer", "BanHammer"))], Some("BanHammer")),
            ("mods/a.jar", vec![("META-INF/mods.toml", "[[mods]]\nmodId=\"forgeessentials\"\n".into()), ("com/forgeessentials/chat/command/CommandMute.class", String::new())], Some("forgeessentials")),
            ("mods/odd.jar", vec![("x/MuteCommand.class", String::new())], Some("odd")),
            // A mod called what a plugin is called isn't that plugin.
            ("mods/a.jar", vec![("fabric.mod.json", fabric("essentials", "Essentials")), ("f1nal/essentials/command/MuteCommand.class", String::new())], Some("Essentials")),
            // Muting voice chat is another matter, as is a sound.
            ("plugins/a.jar", vec![("plugin.yml", "name: SVC-Mute\ncommands:\n  mute:\n    description: x\n".into())], None),
            ("mods/a.jar", vec![("fabric.mod.json", fabric("plasmovoice", "Plasmo Voice")), ("su/plo/voice/server/command/VoiceMuteCommand.class", String::new())], None),
            ("mods/a.jar", vec![("fabric.mod.json", fabric("sodium", "Sodium")), ("x/MuteButton.class", String::new())], None),
            // Turned off.
            ("plugins/a.jar.disabled", vec![("plugin.yml", "name: LiteBans\n".into())], None),
        ];
        for (file, entries, expected) in table {
            let dir = server("jars");
            jar(&dir, file, &entries.iter().map(|(name, text)| (*name, text.as_str())).collect::<Vec<_>>());
            assert_eq!(read(&dir, "Alex", None, NOW), expected.map_or(Mute::None, cant_tell), "{entries:?}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_folder_left_behind_doesnt_silence_anyone_and_changes_are_noticed() {
        let dir = server("left");
        put(&dir, "plugins/LiteBans/config.yml", "x: y\n");
        put(&dir, "plugins/broken.jar", "not a jar");
        assert_eq!(read(&dir, "Alex", None, NOW), Mute::None);
        jar(&dir, "plugins/LiteBans.jar", &[("plugin.yml", "name: LiteBans\n")]);
        assert_eq!(read(&dir, "Alex", None, NOW), cant_tell("LiteBans"));
        std::fs::remove_file(dir.join("plugins/LiteBans.jar")).unwrap();
        assert_eq!(read(&dir, "Alex", None, NOW), Mute::None);
        // EssentialsX's file left behind means nothing without it either; with it, a mute it knows
        // of counts for more than one nobody can read.
        put(&dir, &format!("plugins/Essentials/userdata/{MOJANG}.yml"), &userdata("Alex", true, 0));
        assert_eq!(read(&dir, "Alex", Some(MOJANG), NOW), Mute::None);
        jar(&dir, "plugins/AdvancedBan.jar", &[("plugin.yml", "name: AdvancedBan\n")]);
        essentials_jar(&dir);
        assert_eq!(read(&dir, "Alex", Some(MOJANG), NOW), muted(None));
        assert_eq!(read(&dir, "Bob", None, NOW), cant_tell("AdvancedBan"));
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(read(Path::new("/nowhere at all"), "Alex", None, NOW), Mute::None);
    }
}
