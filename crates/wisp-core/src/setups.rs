//! Playing with the same setup as a friend: one shares an instance, the other gets a copy that
//! follows it. What travels is a list (which files, by their SHA-1), never the files: each Wisp
//! gets them from Modrinth itself, so a list can only ever ask for what Modrinth serves, and what
//! Modrinth doesn't have is named instead. Changes wait until the follower presses Play. Mods
//! they added, turned off or took out themselves stay that way, and everyone keeps their own
//! settings and worlds.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use crate::hosting::pack::hash_file;
use crate::http::HttpClient;
use crate::instances::{GAME_DIR, Instance, Loader, ModpackOrigin};
use crate::inventory::{self, DISABLED, InventoryError, Scan};
use crate::launch::{Download, Progress};
use crate::{modrinth, share};

/// Files in one message: relays turn big ones away.
const PART_FILES: usize = 100;
const MAX_PARTS: u32 = 15;
const MAX_FROM_ONE: usize = 20;
const NAME_LIMIT: usize = 60;
const OWN_LIMIT: usize = 40;
const FOLDERS: [(&str, &str); 3] = [("mods", ".jar"), ("resourcepacks", ".zip"), ("shaderpacks", ".zip")];

/// A file in a setup: where it goes in the game folder and its SHA-1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupFile {
    #[serde(rename = "p")]
    pub path: String,
    #[serde(rename = "h")]
    pub sha1: String,
}

/// What an instance is made of, as one friend tells another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub id: String,
    /// When it last changed, in Unix milliseconds: a higher one is newer.
    pub rev: i64,
    pub name: String,
    pub game_version: String,
    pub loader: Loader,
    #[serde(default)]
    pub loader_version: Option<String>,
    /// The modpack it started from, for its configs.
    #[serde(default)]
    pub modpack: Option<ModpackOrigin>,
    pub files: Vec<SetupFile>,
    /// Names of turned-on mods and packs Modrinth doesn't have.
    #[serde(default)]
    pub own: Vec<String>,
}

fn line(text: &str, limit: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(limit).collect::<String>().trim().to_string()
}

/// "mods/<name>.jar", "resourcepacks/<name>.zip" or "shaderpacks/<name>.zip", nothing else.
fn safe_path(path: &str) -> bool {
    path.split_once('/').is_some_and(|(folder, name)| {
        FOLDERS.iter().any(|(known, ending)| *known == folder && name.to_ascii_lowercase().ends_with(ending))
            && !name.starts_with('.')
            && name.len() <= 200
            && name.chars().all(|c| !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    })
}

fn plain_version(version: &str) -> bool {
    !version.is_empty() && version.len() <= 60 && version.chars().all(|c| c.is_ascii_alphanumeric() || " .-_+".contains(c))
}

impl Setup {
    /// Reads an instance's setup off a scan (identified). `rev` stays 0 until it's sent.
    pub fn of(id: &str, instance: &Instance, scan: &Scan) -> Self {
        let mut files = Vec::new();
        let mut own = Vec::new();
        for file in scan.shareable() {
            if file.url.is_some() && safe_path(&file.path) {
                files.push(SetupFile { path: file.path, sha1: file.sha1 });
            } else {
                own.push(file.path.rsplit('/').next().unwrap_or(&file.path).to_string());
            }
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        own.sort();
        Self { id: id.into(), rev: 0, name: instance.name.clone(), game_version: instance.game_version.clone(), loader: instance.loader, loader_version: instance.loader_version.clone(), modpack: instance.modpack.clone(), files, own }
    }

    /// The same for the same setup, whatever its `rev`.
    pub fn fingerprint(&self) -> String {
        let bytes = serde_json::to_vec(&Self { rev: 0, ..self.clone() }).unwrap_or_default();
        Sha1::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Cut up for sending: each has everything but only its share of the files.
    pub fn parts(&self) -> Vec<Self> {
        if self.files.is_empty() {
            return vec![self.clone()];
        }
        self.files.chunks(PART_FILES).take(MAX_PARTS as usize).map(|files| Self { files: files.to_vec(), ..self.clone() }).collect()
    }

    /// Without anything a well-meaning Wisp wouldn't send; None when it makes no sense at all.
    pub fn cleaned(mut self) -> Option<Self> {
        let id_ok = !self.id.is_empty() && self.id.len() <= 64 && self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !id_ok || !plain_version(&self.game_version) {
            return None;
        }
        self.name = Some(line(&self.name, NAME_LIMIT)).filter(|name| !name.is_empty()).unwrap_or_else(|| "Shared setup".into());
        self.loader_version = self.loader_version.filter(|version| plain_version(version));
        let modrinth_id = |id: &str| !id.is_empty() && id.len() <= 20 && id.chars().all(|c| c.is_ascii_alphanumeric());
        self.modpack = self.modpack.filter(|pack| modrinth_id(&pack.project_id) && modrinth_id(&pack.version_id));
        self.files.retain(|file| safe_path(&file.path) && file.sha1.len() == 40 && file.sha1.chars().all(|c| c.is_ascii_hexdigit()));
        self.files.truncate(PART_FILES);
        self.own = self.own.iter().map(|name| line(name, NAME_LIMIT)).filter(|name| !name.is_empty()).take(OWN_LIMIT).collect();
        Some(self)
    }
}

/// A friend an instance is shared with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct With {
    pub code: String,
    /// The newest version their Wisp said it has.
    #[serde(default)]
    pub has: i64,
    #[serde(default)]
    pub sent_at: i64,
    /// Whether they took it (None: no answer yet).
    #[serde(default)]
    pub following: Option<bool>,
}

/// An instance of ours that friends follow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    pub id: String,
    pub instance_id: String,
    #[serde(default)]
    pub rev: i64,
    #[serde(default)]
    pub fingerprint: String,
    pub with: Vec<With>,
}

/// Parts of a newer version still coming in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Arriving {
    rev: i64,
    parts: BTreeMap<u32, Vec<SetupFile>>,
}

/// A friend's setup, offered to us or followed by one of our instances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Following {
    /// The friend's code.
    pub from: String,
    /// The newest version, all of it.
    pub setup: Setup,
    pub at: i64,
    /// The instance that follows it, once it was taken.
    #[serde(default)]
    pub instance_id: Option<String>,
    /// The version that instance has (0: none of it yet).
    #[serde(default)]
    pub applied: i64,
    /// What it brought there: path -> SHA-1.
    #[serde(default)]
    pub brought: HashMap<String, String>,
    #[serde(default)]
    arriving: Option<Arriving>,
}

impl Following {
    /// How many mods and packs differ from what was brought.
    pub fn changes(&self) -> usize {
        let new = self.setup.files.iter().filter(|file| self.brought.get(&file.path) != Some(&file.sha1)).count();
        let gone = self.brought.keys().filter(|path| !self.setup.files.iter().any(|file| file.path == **path)).count();
        new.max(gone)
    }
}

/// What a message from a friend meant.
#[derive(Debug, Clone, PartialEq)]
pub enum Arrived {
    /// Not all there yet, old, or not for us.
    Nothing,
    /// We have this already: say so again.
    Known,
    /// A setup offered for the first time.
    Offered,
    /// A newer version of one we follow.
    Changed,
}

/// The setups shared with friends and followed from them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setups {
    pub shared: Vec<Shared>,
    pub following: Vec<Following>,
}

impl Setups {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let part = path.with_extension("json.part");
        std::fs::write(&part, serde_json::to_vec(self).map_err(std::io::Error::other)?)?;
        std::fs::rename(part, path)
    }

    /// Takes in one part of a setup (cleaned) from a friend.
    pub fn arrive(&mut self, from: &str, setup: Setup, part: u32, parts: u32, now: i64) -> Arrived {
        if parts == 0 || parts > MAX_PARTS || part >= parts || setup.rev <= 0 {
            return Arrived::Nothing;
        }
        let at = self.following.iter().position(|one| one.from == from && one.setup.id == setup.id);
        if let Some(at) = at
            && self.following[at].setup.rev >= setup.rev
        {
            return if self.following[at].setup.rev == setup.rev { Arrived::Known } else { Arrived::Nothing };
        }
        let at = match at {
            Some(at) => at,
            None => {
                if self.following.iter().filter(|one| one.from == from).count() >= MAX_FROM_ONE {
                    return Arrived::Nothing;
                }
                self.following.push(Following { from: from.into(), setup: Setup { rev: 0, files: Vec::new(), ..setup.clone() }, at: now, instance_id: None, applied: 0, brought: HashMap::new(), arriving: None });
                self.following.len() - 1
            }
        };
        let one = &mut self.following[at];
        let mut arriving = one.arriving.take().filter(|arriving| arriving.rev >= setup.rev).unwrap_or(Arriving { rev: setup.rev, parts: BTreeMap::new() });
        if arriving.rev == setup.rev {
            arriving.parts.insert(part, setup.files.clone());
        }
        if arriving.parts.len() < parts as usize {
            one.arriving = Some(arriving);
            return Arrived::Nothing;
        }
        let first = one.setup.rev == 0;
        one.setup = Setup { files: arriving.parts.into_values().flatten().collect(), ..setup };
        one.at = now;
        if first { Arrived::Offered } else if one.instance_id.is_some() { Arrived::Changed } else { Arrived::Nothing }
    }

    /// A friend stopped sharing one. Returns it when there was something to stop.
    pub fn ended(&mut self, from: &str, id: &str) -> Option<Following> {
        let at = self.following.iter().position(|one| one.from == from && one.setup.id == id)?;
        Some(self.following.remove(at))
    }

    /// A friend's Wisp said what it has. Returns whether that's news.
    pub fn answered(&mut self, from: &str, id: &str, rev: i64, following: Option<bool>) -> bool {
        let Some(with) = self.shared.iter_mut().find(|shared| shared.id == id).and_then(|shared| shared.with.iter_mut().find(|with| with.code == from)) else {
            return false;
        };
        let news = following.is_some() && with.following != following;
        with.has = with.has.max(rev);
        with.following = following.or(with.following);
        news
    }

    /// The offers and followed setups that are whole.
    pub fn whole(&self) -> impl Iterator<Item = &Following> {
        self.following.iter().filter(|one| one.setup.rev > 0)
    }

    pub fn followed_by(&self, instance_id: &str) -> Option<&Following> {
        self.following.iter().find(|one| one.instance_id.as_deref() == Some(instance_id))
    }
}

/// What bringing an instance up to date with a setup takes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// Where each goes, "….disabled" for one that's turned off here.
    pub get: Vec<(String, SetupFile)>,
    pub remove: Vec<String>,
    /// What the setup accounts for from now on.
    pub brought: HashMap<String, String>,
}

/// Compares a setup with what's in the game folder. Files the player took out, turned off or
/// swapped for their own stay as they are.
pub fn plan(setup: &Setup, game_dir: &Path, brought: &HashMap<String, String>) -> Plan {
    let here = |path: &str| [path.to_string(), format!("{path}{DISABLED}")].into_iter().find(|path| game_dir.join(path).is_file());
    let is = |path: &str, sha1: &str| hash_file(&game_dir.join(path)).is_some_and(|(found, _)| found.eq_ignore_ascii_case(sha1));
    let mut plan = Plan::default();
    for file in &setup.files {
        plan.brought.insert(file.path.clone(), file.sha1.clone());
        let before = brought.get(&file.path);
        if before == Some(&file.sha1) {
            continue;
        }
        match here(&file.path) {
            None => plan.get.push((file.path.clone(), file.clone())),
            Some(there) if is(&there, &file.sha1) => {}
            Some(there) if before.is_some() => plan.get.push((there, file.clone())),
            // Their own file under the same name.
            Some(_) => {
                plan.brought.remove(&file.path);
            }
        }
    }
    for (path, sha1) in brought {
        if !plan.brought.contains_key(path)
            && let Some(there) = here(path)
            && is(&there, sha1)
        {
            plan.remove.push(there);
        }
    }
    plan.remove.sort();
    plan
}

/// What bringing changes in did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Brought {
    pub added: usize,
    pub removed: usize,
    /// File names Modrinth no longer has.
    pub lost: Vec<String>,
    #[serde(skip)]
    pub files: HashMap<String, String>,
}

/// Brings an instance's mods and packs up to date with a setup. Nothing is taken out before
/// everything new is there, and what's taken out can be put back from the Content tab.
/// `first`: the instance was just made for it, so whatever else is in it (a modpack's mods the
/// friend turned off) is turned off.
#[allow(clippy::too_many_arguments)]
pub async fn bring(client: &HttpClient, instance_dir: &Path, setup: &Setup, brought: &HashMap<String, String>, first: bool, concurrency: usize, progress: &Arc<Progress>, now: i64) -> Result<Brought, InventoryError> {
    let game_dir = instance_dir.join(GAME_DIR);
    let planned = {
        let (setup, game_dir, brought) = (setup.clone(), game_dir.clone(), brought.clone());
        tokio::task::spawn_blocking(move || plan(&setup, &game_dir, &brought)).await.map_err(std::io::Error::other)?
    };
    let mut done = Brought { files: planned.brought, ..Brought::default() };
    // What came before under another name (an older build), and what the player did with it.
    let older: Vec<(&String, &String)> = brought.iter().filter(|(path, _)| !done.files.contains_key(*path)).collect();
    let hashes: Vec<String> = planned.get.iter().map(|(_, file)| &file.sha1).chain(older.iter().map(|(_, sha1)| *sha1)).cloned().collect();
    let versions = modrinth::versions_by_hashes(client, &hashes).await?;
    let mut before = inventory::scan(instance_dir);
    before.identify(client, now).await;
    let here = before.project_ids();
    let (mut turned_off, mut taken_out) = (HashSet::new(), HashSet::new());
    for (path, sha1) in older {
        let Some(project) = versions.get(sha1).map(|version| version.project_id.as_str()) else { continue };
        if game_dir.join(format!("{path}{DISABLED}")).is_file() {
            turned_off.insert(project);
        } else if !game_dir.join(path).is_file() && !here.contains(project) {
            taken_out.insert(project);
        }
    }
    let mut downloads = Vec::new();
    let mut projects = Vec::new();
    for (target, file) in &planned.get {
        let version = versions.get(&file.sha1);
        let Some((version, found)) = version.and_then(|version| Some((version, version.files.iter().find(|one| one.sha1.as_deref() == Some(file.sha1.as_str()))?))) else {
            done.files.remove(&file.path);
            done.lost.push(file.path.rsplit('/').next().unwrap_or(&file.path).to_string());
            continue;
        };
        if taken_out.contains(version.project_id.as_str()) {
            continue;
        }
        // A newer build of a mod the player turned off comes in turned off.
        let target = if turned_off.contains(version.project_id.as_str()) && !target.ends_with(DISABLED) { format!("{target}{DISABLED}") } else { target.clone() };
        if let Some(parent) = game_dir.join(&target).parent() {
            std::fs::create_dir_all(parent)?;
        }
        projects.push(version.project_id.clone());
        downloads.push(Download { url: found.url.clone(), path: game_dir.join(&target), sha1: Some(file.sha1.clone()), size: Some(found.size), executable: false });
    }
    done.added = downloads.len();
    let targets: Vec<PathBuf> = downloads.iter().map(|download| download.path.clone()).collect();
    share::fetch(client, instance_dir, downloads, concurrency, progress).await.map_err(|error| InventoryError::Io(std::io::Error::other(error.to_string())))?;
    if let Some(missing) = targets.iter().find(|path| !path.is_file()) {
        return Err(InventoryError::Missing(missing.file_name().unwrap_or_default().to_string_lossy().into_owned()));
    }

    let mut remove = planned.remove;
    // Another build of a mod that just came in would stop the game from starting.
    let mut scan = inventory::scan(instance_dir);
    scan.identify(client, now).await;
    for file in scan.shareable() {
        let wanted = setup.files.iter().any(|one| one.path == file.path);
        if !wanted && !remove.contains(&file.path) {
            if file.project_id.is_some_and(|project| projects.contains(&project)) {
                remove.push(file.path);
            } else if first {
                let _ = inventory::set_enabled(instance_dir, &file.path, false);
            }
        }
    }
    for path in &remove {
        if inventory::remove(instance_dir, path, now).is_ok() {
            done.removed += 1;
        }
    }
    Ok(done)
}

/// After the setup moved to another Minecraft or loader: the mods the player added themselves
/// get their build for it, or wait turned off until there is one. `instance` is on the new
/// version already.
pub async fn move_own(client: &HttpClient, instance: &Instance, instance_dir: &Path, setup: &Setup, concurrency: usize, curseforge_key: Option<&str>, now: i64) -> Result<inventory::Moved, InventoryError> {
    let mut scan = inventory::scan(instance_dir);
    scan.identify(client, now).await;
    let mut items = scan.items(instance, instance_dir, None);
    items.retain(|item| !setup.files.iter().any(|file| file.path == item.file));
    let plan = scan.plan_move(client, &items, &instance.game_version, instance.loader).await?;
    Ok(inventory::apply_move(client, instance, instance_dir, &plan, concurrency, curseforge_key, now).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha1(bytes: &[u8]) -> String {
        Sha1::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn setup(rev: i64, files: &[(&str, &[u8])]) -> Setup {
        Setup {
            id: "abc".into(),
            rev,
            name: "Together".into(),
            game_version: "26.3".into(),
            loader: Loader::Fabric,
            loader_version: None,
            modpack: None,
            files: files.iter().map(|(path, bytes)| SetupFile { path: path.to_string(), sha1: sha1(bytes) }).collect(),
            own: vec![],
        }
    }

    #[test]
    fn a_setup_comes_in_parts_and_only_whole_ones_count() {
        let names: Vec<String> = (0..250).map(|n| format!("mods/{n:03}.jar")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), name.as_bytes())).collect();
        let whole = setup(5, &files);
        let parts = whole.parts();
        assert_eq!(parts.len(), 3);
        // Small enough for any relay, even wrapped twice.
        assert!(parts.iter().all(|part| serde_json::to_vec(part).unwrap().len() < 16_000));
        let mut setups = Setups::default();
        assert_eq!(setups.arrive("alex", parts[2].clone(), 2, 3, 1), Arrived::Nothing);
        assert_eq!(setups.arrive("alex", parts[0].clone(), 0, 3, 1), Arrived::Nothing);
        assert_eq!(setups.whole().count(), 0);
        assert_eq!(setups.arrive("alex", parts[1].clone(), 1, 3, 1), Arrived::Offered);
        assert_eq!(setups.following[0].setup, whole);
        assert_eq!(setups.arrive("alex", parts[1].clone(), 1, 3, 1), Arrived::Known);
        assert_eq!(setups.arrive("alex", setup(4, &[]), 0, 1, 1), Arrived::Nothing);
        // A newer one while it's only on offer replaces it quietly; once followed it's a change.
        assert_eq!(setups.arrive("alex", setup(6, &[("mods/a.jar", b"a")]), 0, 1, 2), Arrived::Nothing);
        setups.following[0].instance_id = Some("mine".into());
        assert_eq!(setups.arrive("alex", setup(7, &[]), 0, 1, 3), Arrived::Changed);
        assert!(setups.followed_by("mine").is_some());
        // Someone else can't end it.
        assert!(setups.ended("sam", "abc").is_none() && setups.ended("alex", "abc").is_some());
    }

    #[test]
    fn nothing_dangerous_gets_through() {
        let mut bad = setup(1, &[("mods/ok.jar", b"1"), ("mods/../../evil.jar", b"2"), ("config/x.jar", b"3"), ("mods/run.exe", b"4"), ("mods/.hidden.jar", b"5"), ("resourcepacks/Faithful.zip", b"6")]);
        bad.files.push(SetupFile { path: "mods/short.jar".into(), sha1: "12".into() });
        bad.name = "\u{7}\n".into();
        bad.modpack = Some(ModpackOrigin { project_id: "../x".into(), version_id: "v".into(), title: String::new(), version_number: String::new() });
        let clean = bad.clone().cleaned().unwrap();
        assert_eq!(clean.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["mods/ok.jar", "resourcepacks/Faithful.zip"]);
        assert_eq!((clean.name.as_str(), clean.modpack), ("Shared setup", None));
        bad.game_version = "26.3/../..".into();
        assert!(bad.cleaned().is_none());
    }

    #[test]
    fn follows_the_friend_and_leaves_the_players_own_choices() {
        let dir = std::env::temp_dir().join(format!("wisp-setups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        let put = |name: &str, bytes: &[u8]| std::fs::write(dir.join("mods").join(name), bytes).unwrap();
        put("kept.jar", b"kept");
        put("off.jar.disabled", b"off");
        put("old.jar", b"old");
        put("changed.jar.disabled", b"changed 1");
        put("mine.jar", b"my own");
        put("same-name.jar", b"my own too");
        // Brought once; the player took "gone" out and "off" is turned off.
        let brought: HashMap<String, String> = [("mods/kept.jar", "kept"), ("mods/off.jar", "off"), ("mods/old.jar", "old"), ("mods/gone.jar", "gone"), ("mods/changed.jar", "changed 1")]
            .map(|(path, bytes)| (path.to_string(), sha1(bytes.as_bytes())))
            .into();
        let new = setup(2, &[("mods/kept.jar", b"kept"), ("mods/off.jar", b"off"), ("mods/gone.jar", b"gone"), ("mods/new.jar", b"new"), ("mods/changed.jar", b"changed 2"), ("mods/same-name.jar", b"theirs")]);
        let plan = plan(&new, &dir, &brought);
        assert_eq!(plan.get.iter().map(|(target, _)| target.as_str()).collect::<Vec<_>>(), ["mods/new.jar", "mods/changed.jar.disabled"]);
        assert_eq!(plan.remove, ["mods/old.jar"]);
        assert!(plan.brought.contains_key("mods/gone.jar") && !plan.brought.contains_key("mods/same-name.jar"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn answers_and_changes_are_counted() {
        let with = |code: &str| With { code: code.into(), has: 0, sent_at: 0, following: None };
        let mut setups = Setups { shared: vec![Shared { id: "s".into(), instance_id: "i".into(), rev: 9, fingerprint: String::new(), with: vec![with("alex")] }], following: vec![] };
        assert!(!setups.answered("alex", "s", 9, None));
        assert!(setups.answered("alex", "s", 9, Some(true)));
        assert!(!setups.answered("alex", "s", 9, Some(true)) && !setups.answered("sam", "s", 9, Some(true)));
        assert_eq!((setups.shared[0].with[0].has, setups.shared[0].with[0].following), (9, Some(true)));
        let a = setup(1, &[("mods/a-1.jar", b"1"), ("mods/b.jar", b"b")]);
        assert_eq!(a.fingerprint(), Setup { rev: 5, ..a.clone() }.fingerprint());
        setups.arrive("alex", setup(2, &[("mods/a-2.jar", b"2"), ("mods/b.jar", b"b")]), 0, 1, 1);
        setups.following[0].brought = a.files.iter().map(|file| (file.path.clone(), file.sha1.clone())).collect();
        assert_eq!(setups.following[0].changes(), 1);
    }
}
