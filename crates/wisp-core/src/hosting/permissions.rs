//! LuckPerms and Vanilla Permissions for a Fabric or Quilt server, chosen together. Each bundles a
//! copy of the same small library (fabric-permissions-api) and the server loads the newer one: when
//! that one changed a method the other mod was built for, the server crashes as soon as anyone
//! joins (LuckPerms 5.5.85 with Vanilla Permissions 0.4.0, on 26.3). So the newest of each isn't
//! good enough: Wisp looks inside the jars and takes the newest two whose copies agree.

use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use super::HostedServer;
use super::content;
use super::roles::{LUCKPERMS, VANILLA_PERMISSIONS};
use crate::HttpClient;
use crate::launch::{self, Download};
use crate::loaders::compare_versions;
use crate::modrinth::{self, ProjectVersion};

/// How many versions of each to look through.
const TRIES: usize = 4;
const MAX_JAR: u64 = 32 * 1024 * 1024;
const EVENT: &str = "me/lucko/fabric/api/permissions/v0/PermissionCheckEvent.class";
const CHECKS: &str = "me/lucko/fabric/api/permissions/v0/Permissions.class";

/// What became of getting them.
#[derive(Debug, PartialEq, Eq)]
pub enum Got {
    /// They're in the folder and work together; the names of what was added.
    Ready(Vec<String>),
    /// No versions for this server's Minecraft version work together (or there are none yet).
    NotOut,
}

/// The copy of fabric-permissions-api a jar bundles: its version, and its public methods.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    version: String,
    event: BTreeSet<String>,
    checks: BTreeSet<String>,
}

impl Api {
    /// Whether mods built for these two copies both work with the newer one.
    fn agrees_with(&self, other: &Self) -> bool {
        let (newer, older) = if compare_versions(&self.version, &other.version).is_ge() { (self, other) } else { (other, self) };
        // LuckPerms implements the event, so it can't have changed at all; the rest is only called.
        newer.event == older.event && older.checks.is_subset(&newer.checks)
    }
}

fn entry<R: Read + Seek>(archive: &mut zip::ZipArchive<R>, name: &str) -> Option<Vec<u8>> {
    let entry = archive.by_name(name).ok()?;
    if entry.size() > MAX_JAR {
        return None;
    }
    let mut bytes = Vec::new();
    entry.take(MAX_JAR).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn open(path: &Path) -> Option<zip::ZipArchive<std::io::BufReader<std::fs::File>>> {
    zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(path).ok()?)).ok()
}

fn api_in(jar: &Path) -> Option<Api> {
    let mut archive = open(jar)?;
    let name = archive.file_names().filter_map(Result::ok).find(|name| name.starts_with("META-INF/jars/") && name.contains("fabric-permissions-api") && name.ends_with(".jar"))?.into_owned();
    let mut inner = zip::ZipArchive::new(Cursor::new(entry(&mut archive, &name)?)).ok()?;
    let metadata: serde_json::Value = serde_json::from_slice(&entry(&mut inner, "fabric.mod.json")?).ok()?;
    Some(Api {
        version: metadata.get("version")?.as_str()?.to_string(),
        event: public_methods(&entry(&mut inner, EVENT)?)?,
        checks: public_methods(&entry(&mut inner, CHECKS)?)?,
    })
}

/// A class file's public methods, each as its name and what it takes and gives back.
fn public_methods(class: &[u8]) -> Option<BTreeSet<String>> {
    struct Bytes<'a>(&'a [u8]);
    impl<'a> Bytes<'a> {
        fn take(&mut self, count: usize) -> Option<&'a [u8]> {
            let (taken, rest) = self.0.split_at_checked(count)?;
            self.0 = rest;
            Some(taken)
        }
        fn u16(&mut self) -> Option<usize> {
            self.take(2).map(|bytes| usize::from(bytes[0]) << 8 | usize::from(bytes[1]))
        }
        fn u32(&mut self) -> Option<usize> {
            Some(self.u16()? << 16 | self.u16()?)
        }
    }
    let mut bytes = Bytes(class);
    if bytes.u32()? != 0xCAFE_BABE {
        return None;
    }
    bytes.take(4)?;
    let count = bytes.u16()?;
    let mut texts: HashMap<usize, String> = HashMap::new();
    let mut at = 1;
    while at < count {
        match bytes.take(1)?[0] {
            1 => {
                let length = bytes.u16()?;
                texts.insert(at, String::from_utf8_lossy(bytes.take(length)?).into_owned());
            }
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => _ = bytes.take(4)?,
            // Long and double take two places.
            5 | 6 => {
                bytes.take(8)?;
                at += 1;
            }
            7 | 8 | 16 | 19 | 20 => _ = bytes.take(2)?,
            15 => _ = bytes.take(3)?,
            _ => return None,
        }
        at += 1;
    }
    bytes.take(6)?;
    let interfaces = bytes.u16()?;
    bytes.take(interfaces * 2)?;
    let mut methods = BTreeSet::new();
    for is_method in [false, true] {
        for _ in 0..bytes.u16()? {
            let (access, name, takes) = (bytes.u16()?, bytes.u16()?, bytes.u16()?);
            for _ in 0..bytes.u16()? {
                bytes.take(2)?;
                let length = bytes.u32()?;
                bytes.take(length)?;
            }
            if is_method && access & 1 == 1 {
                methods.insert(format!("{}{}", texts.get(&name)?, texts.get(&takes)?));
            }
        }
    }
    Some(methods)
}

/// LuckPerms' and Vanilla Permissions' jars in a mods folder (the ones that are on).
fn found_in(mods: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let mut found = (None, None);
    for path in std::fs::read_dir(mods).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|extension| extension == "jar")) {
        // By name first, so other mods' jars aren't opened.
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        if name.contains("luckperms") {
            found.0 = Some(path);
        } else if ["vanilla-permissions", "vanillapermissions", "vanilla_permissions"].iter().any(|part| name.contains(part)) {
            found.1 = Some(path);
        }
    }
    found
}

/// Whether both are in the server's mods folder, and work together.
pub fn both_work(dir: &Path) -> bool {
    match found_in(&dir.join("mods")) {
        (Some(luckperms), Some(vanilla)) => work_together(&luckperms, &vanilla),
        _ => false,
    }
}

/// Whether both are there and would crash the server when someone joins.
pub fn both_clash(dir: &Path) -> bool {
    matches!(found_in(&dir.join("mods")), (Some(luckperms), Some(vanilla)) if !work_together(&luckperms, &vanilla))
}

fn work_together(luckperms: &Path, vanilla: &Path) -> bool {
    match (api_in(luckperms), api_in(vanilla)) {
        (Some(one), Some(other)) => one.agrees_with(&other),
        // No copy to compare (other builds of them): as the loader has it.
        _ => true,
    }
}

/// Turns Vanilla Permissions off (its jar stays, ".disabled"), for a pair that would crash the
/// server and can't be put right now.
pub fn set_vanilla_aside(dir: &Path) -> std::io::Result<()> {
    if let (_, Some(vanilla)) = found_in(&dir.join("mods")) {
        let mut off = vanilla.clone().into_os_string();
        off.push(".disabled");
        std::fs::rename(vanilla, off)?;
    }
    Ok(())
}

/// The Minecraft version a hotfix fixes, for the ones named by year: 26.4 for 26.4.1. Mods made
/// for one mostly run on the other, before they're listed for it.
fn hotfix_of(game_version: &str) -> Option<String> {
    let parts: Vec<&str> = game_version.split('.').collect();
    let [year, drop, _] = parts.as_slice() else {
        return None;
    };
    (year.parse::<u32>().ok()? >= 26 && drop.parse::<u32>().is_ok()).then(|| format!("{year}.{drop}"))
}

/// Whether a jar says it runs on a Minecraft version it isn't listed for. Only plain rules count.
fn says_it_runs_on(jar: &Path, game_version: &str) -> bool {
    let metadata = open(jar).and_then(|mut archive| entry(&mut archive, "fabric.mod.json")).and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let Some(metadata) = metadata else {
        return false;
    };
    match metadata.get("depends").and_then(|depends| depends.get("minecraft")) {
        None => true,
        Some(rule) => rule.as_str().is_some_and(|rule| accepts(rule, game_version)),
    }
}

fn accepts(rule: &str, game_version: &str) -> bool {
    let rule = rule.trim();
    if rule == "*" {
        return true;
    }
    if let Some(least) = rule.strip_prefix(">=") {
        let least = least.trim().trim_end_matches('-');
        return !least.contains([' ', '<', '|']) && compare_versions(game_version, least).is_ge();
    }
    let series = rule.strip_prefix('~').or_else(|| rule.strip_suffix(".x"));
    series.is_some_and(|series| hotfix_of(game_version).is_some_and(|fixed| fixed == series.trim()))
}

/// A project's versions for the server, best first, and whether they're listed for exactly its
/// Minecraft version.
async fn versions(client: &HttpClient, server: &HostedServer, project: &str) -> Result<Vec<(ProjectVersion, bool)>, String> {
    let (_, loaders) = content::kind_of(server).ok_or("This server can't take mods.")?;
    let mut found = Vec::new();
    let hotfixed = hotfix_of(&server.game_version);
    for (game_version, exact) in std::iter::once((server.game_version.clone(), true)).chain(hotfixed.map(|version| (version, false))) {
        let mut listed = modrinth::project_versions(client, project, &loaders, &[game_version.as_str()]).await.map_err(|error| error.to_string())?;
        listed.sort_by(|a, b| (b.version_type == "release").cmp(&(a.version_type == "release")).then_with(|| b.date_published.cmp(&a.date_published)));
        for version in listed {
            if !found.iter().any(|(kept, _): &(ProjectVersion, bool)| kept.id == version.id) {
                found.push((version, exact));
            }
        }
    }
    found.truncate(TRIES);
    Ok(found)
}

/// Puts a LuckPerms and a Vanilla Permissions that work together in the server's mods folder, with
/// what they need. Nothing changes when there's no such pair.
pub async fn get(client: &HttpClient, server: &HostedServer, dir: &Path) -> Result<Got, String> {
    if both_work(dir) {
        return Ok(Got::Ready(Vec::new()));
    }
    let desk = std::env::temp_dir().join(format!("wisp-permissions-{}-{}", std::process::id(), server.id));
    let picked = pick(client, server, &desk).await;
    let _ = std::fs::remove_dir_all(&desk);
    let Some(pair) = picked? else {
        return Ok(Got::NotOut);
    };
    // Copies that don't go together make way, wherever they came from.
    let (luckperms, vanilla) = found_in(&dir.join("mods"));
    let wanted: Vec<&str> = pair.iter().flat_map(|version| version.files.iter().map(|file| file.filename.as_str())).collect();
    for old in [luckperms, vanilla].into_iter().flatten() {
        let name = old.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !wanted.contains(&name.as_str()) {
            std::fs::remove_file(&old).map_err(|error| format!("Couldn't replace {name}: {error}"))?;
            content::forget(dir, &name);
        }
    }
    for name in wanted {
        // The same one, turned off before (see `set_vanilla_aside`).
        let _ = std::fs::remove_file(dir.join("mods").join(format!("{name}.disabled")));
    }
    let mut added = Vec::new();
    for version in pair {
        added.extend(content::install_version(client, server, dir, version).await?);
    }
    Ok(Got::Ready(added))
}

/// The newest LuckPerms with the newest Vanilla Permissions that goes with it.
async fn pick(client: &HttpClient, server: &HostedServer, desk: &Path) -> Result<Option<[ProjectVersion; 2]>, String> {
    let (luckperms, vanilla) = tokio::try_join!(versions(client, server, LUCKPERMS), versions(client, server, VANILLA_PERMISSIONS))?;
    let mut others: Vec<Option<Option<Api>>> = vec![None; vanilla.len()];
    for (one, exact) in &luckperms {
        let Some(api) = look_inside(client, server, desk, one, *exact).await? else {
            continue;
        };
        for (index, (other, exact)) in vanilla.iter().enumerate() {
            if others[index].is_none() {
                others[index] = Some(look_inside(client, server, desk, other, *exact).await?);
            }
            if others[index].as_ref().and_then(Option::as_ref).is_some_and(|other| api.agrees_with(other)) {
                return Ok(Some([one.clone(), other.clone()]));
            }
        }
    }
    Ok(None)
}

/// The library a version bundles, if it runs on this server at all.
async fn look_inside(client: &HttpClient, server: &HostedServer, desk: &Path, version: &ProjectVersion, exact: bool) -> Result<Option<Api>, String> {
    let Some(file) = content::jar_of(version) else {
        return Ok(None);
    };
    let path = desk.join(&version.id).with_extension("jar");
    launch::download_with_progress(client, vec![Download { url: file.url.clone(), path: path.clone(), sha1: file.sha1.clone(), size: Some(file.size), executable: false }], 1, &|_| {})
        .await
        .map_err(|error| format!("Couldn't download {}: {error}", version.name))?;
    Ok(if exact || says_it_runs_on(&path, &server.game_version) { api_in(&path) } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(version: &str, event: &str, checks: &[&str]) -> Api {
        Api { version: version.into(), event: [event.to_string()].into(), checks: checks.iter().map(|check| check.to_string()).collect() }
    }

    #[test]
    fn copies_agree_when_the_newer_one_kept_what_the_older_had() {
        // What 0.7.2 changed: the event takes a CommandSourceStack now.
        let old = api("0.7.0", "onPermissionCheck(LSharedSuggestionProvider;)", &["check"]);
        let new = api("0.7.2", "onPermissionCheck(LCommandSourceStack;)", &["check", "more"]);
        assert!(!old.agrees_with(&new) && !new.agrees_with(&old), "whichever way round");
        assert!(old.agrees_with(&old.clone()));
        assert!(old.agrees_with(&api("0.7.1", "onPermissionCheck(LSharedSuggestionProvider;)", &["check", "more"])), "only more to call");
        assert!(!old.agrees_with(&api("0.7.1", "onPermissionCheck(LSharedSuggestionProvider;)", &["more"])), "one it calls is gone");
    }

    #[test]
    fn hotfixes_take_what_was_made_for_the_version_they_fix() {
        assert_eq!(hotfix_of("26.4.1").as_deref(), Some("26.4"));
        assert_eq!(hotfix_of("26.4"), None);
        assert_eq!(hotfix_of("1.21.11"), None, "those were versions of their own");
        assert!(accepts(">=26.4", "26.4.1"));
        assert!(accepts(">=26.4-", "26.4.1"));
        assert!(accepts("~26.4", "26.4.1"));
        assert!(accepts("26.4.x", "26.4.1"));
        assert!(!accepts("26.4", "26.4.1"));
        assert!(!accepts(">=26.4 <26.4.1", "26.4.1"));
        assert!(!accepts(">=26.5", "26.4.1"));
    }

    #[test]
    fn reads_the_methods_of_a_class() {
        // interface A { void go(int); } with a Long in its constants, by hand.
        let mut class: Vec<u8> = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 65, 0, 8];
        for text in ["A", "go", "(I)V"] {
            class.extend([1, 0, text.len() as u8]);
            class.extend(text.as_bytes());
        }
        class.extend([5, 0, 0, 0, 0, 0, 0, 0, 1]); // 4 and 5
        class.extend([7, 0, 1]); // 6
        class.extend([7, 0, 1]); // 7
        class.extend([6, 0, 0, 6, 0, 7, 0, 0, 0, 0]); // access, this, super, no interfaces, no fields
        class.extend([0, 1, 0, 1, 0, 2, 0, 3, 0, 0]); // one public method, no attributes
        assert_eq!(public_methods(&class), Some(["go(I)V".to_string()].into()));
        assert_eq!(public_methods(b"not a class"), None);
        assert_eq!(public_methods(&class[..class.len() - 3]), None);
    }
}
