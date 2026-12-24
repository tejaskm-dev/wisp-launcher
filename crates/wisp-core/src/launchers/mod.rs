//! Other Minecraft launchers on this computer, and what's in them, for bringing over (`bring`).
//! Everything here only reads: what another launcher has stays exactly as it is.
//!
//! Each launcher keeps its instances in its own way; `read` knows them. One that Wisp doesn't know
//! can still be brought in by picking its folder (`look_in`).

mod bring;
mod icon;
mod read;

use std::path::{Path, PathBuf};

use serde::Serialize;

pub use bring::{Brought, Sizes, Step, Wish, already, bring_over, measure, room_for};

use crate::instances::Loader;
use crate::{servers, worlds};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Official,
    Prism,
    PolyMc,
    MultiMc,
    Modrinth,
    CurseForge,
    AtLauncher,
    GdLauncher,
    Ftb,
    SkLauncher,
    TLauncher,
    Lunar,
    Feather,
    /// A folder the player picked.
    Folder,
}

impl Kind {
    const KNOWN: [Kind; 13] = [
        Kind::Official,
        Kind::Prism,
        Kind::Modrinth,
        Kind::CurseForge,
        Kind::MultiMc,
        Kind::PolyMc,
        Kind::AtLauncher,
        Kind::GdLauncher,
        Kind::Ftb,
        Kind::SkLauncher,
        Kind::TLauncher,
        Kind::Lunar,
        Kind::Feather,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Official => "Minecraft Launcher",
            Kind::Prism => "Prism Launcher",
            Kind::PolyMc => "PolyMC",
            Kind::MultiMc => "MultiMC",
            Kind::Modrinth => "Modrinth App",
            Kind::CurseForge => "CurseForge",
            Kind::AtLauncher => "ATLauncher",
            Kind::GdLauncher => "GDLauncher",
            Kind::Ftb => "FTB App",
            Kind::SkLauncher => "SKLauncher",
            Kind::TLauncher => "TLauncher",
            Kind::Lunar => "Lunar Client",
            Kind::Feather => "Feather",
            Kind::Folder => "Your folder",
        }
    }
}

/// Where programs keep their things on this computer. Tests make one of their own.
#[derive(Debug, Clone)]
pub struct Places {
    pub home: PathBuf,
    /// Application Support, AppData\Roaming, or ~/.local/share.
    pub data: PathBuf,
    /// AppData\Local on Windows; the same as `data` elsewhere.
    pub local: PathBuf,
    /// Where apps are installed.
    pub apps: Vec<PathBuf>,
}

impl Places {
    pub fn here() -> Option<Self> {
        let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        let home = var("HOME").or_else(|| var("USERPROFILE"))?;
        Some(if cfg!(target_os = "macos") {
            let data = home.join("Library/Application Support");
            Self { local: data.clone(), data, apps: vec!["/Applications".into(), home.join("Applications")], home }
        } else if cfg!(windows) {
            let data = var("APPDATA").unwrap_or_else(|| home.join("AppData/Roaming"));
            let local = var("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData/Local"));
            // (The Microsoft Store puts the official one in XboxGames.)
            let store = var("SystemDrive").map(|drive| PathBuf::from(format!("{}\\XboxGames", drive.display())));
            let apps = [Some(local.join("Programs")), var("ProgramFiles"), var("ProgramFiles(x86)"), Some(local.clone()), Some(data.clone()), store].into_iter().flatten().collect();
            Self { data, local, apps, home }
        } else {
            let data = var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
            Self { local: data.clone(), apps: vec![data.join("icons"), "/usr/share/icons".into(), "/var/lib/flatpak/exports/share/icons".into(), "/usr/share/pixmaps".into()], data, home }
        })
    }

    /// Where Minecraft itself keeps everything, which several launchers share.
    fn minecraft(&self) -> Vec<PathBuf> {
        vec![self.data.join("minecraft"), self.data.join(".minecraft"), self.home.join(".minecraft"), self.home.join(".var/app/com.mojang.Minecraft/.minecraft")]
    }

    /// The folders a launcher may keep its things in, the likeliest first.
    fn of(&self, kind: Kind) -> Vec<PathBuf> {
        let flatpak = |id: &str, name: &str| self.home.join(".var/app").join(id).join("data").join(name);
        match kind {
            Kind::Prism => vec![self.data.join("PrismLauncher"), flatpak("org.prismlauncher.PrismLauncher", "PrismLauncher")],
            Kind::PolyMc => vec![self.data.join("PolyMC"), flatpak("org.polymc.PolyMC", "PolyMC")],
            Kind::MultiMc => {
                let mut places = vec![self.data.join("MultiMC"), self.data.join("multimc")];
                places.extend(self.apps.iter().flat_map(|apps| [apps.join("MultiMC.app/Data"), apps.join("MultiMC")]));
                places
            }
            Kind::Modrinth => vec![self.data.join("ModrinthApp"), self.data.join("com.modrinth.theseus"), flatpak("com.modrinth.ModrinthApp", "ModrinthApp")],
            Kind::CurseForge => vec![self.home.join("curseforge/minecraft"), self.home.join("Documents/curseforge/minecraft"), self.home.join("Documents/CurseForge/minecraft")],
            Kind::AtLauncher => vec![self.data.join("ATLauncher"), self.data.join("atlauncher"), self.home.join("ATLauncher"), self.home.join(".atlauncher"), self.home.join(".var/app/com.atlauncher.ATLauncher/data")],
            Kind::GdLauncher => vec![self.data.join("gdlauncher_carbon/data"), self.data.join("gdlauncher_carbon")],
            Kind::Ftb => vec![self.home.join(".ftba"), self.local.join(".ftba"), self.data.join(".ftba")],
            Kind::Official | Kind::SkLauncher | Kind::TLauncher | Kind::Lunar | Kind::Feather => self.minecraft(),
            Kind::Folder => Vec::new(),
        }
    }

    /// Whether a launcher that plays from Minecraft's own folder is on this computer.
    fn has(&self, kind: Kind, minecraft: &Path) -> bool {
        match kind {
            Kind::Official => minecraft.join("launcher_profiles.json").is_file() || minecraft.join("launcher_profiles_microsoft_store.json").is_file() || worlds::list(minecraft).first().is_some(),
            Kind::SkLauncher => minecraft.join("sklauncher").is_dir() || self.data.join("sklauncher").is_dir(),
            Kind::TLauncher => minecraft.join("TlauncherProfiles.json").is_file() || self.data.join(".tlauncher").is_dir() || self.data.join("tlauncher").is_dir(),
            Kind::Lunar => self.home.join(".lunarclient").is_dir(),
            Kind::Feather => self.data.join(".feather").is_dir() || self.home.join(".feather").is_dir() || self.data.join("feather").is_dir(),
            _ => false,
        }
    }
}

/// A launcher that's on this computer.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Launcher {
    /// Its kind and folder: the same one every time it's looked for.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub folder: PathBuf,
    /// Its own icon from this computer, as a data URL.
    pub icon: Option<String>,
    /// The launcher (its id) that plays from the very same folder, listed before this one.
    pub same_as: Option<String>,
    pub setups: Vec<Setup>,
}

/// One instance (or profile, or installation) of another launcher.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    /// Its folder, as text.
    pub id: String,
    pub name: String,
    /// None: the newest Minecraft, or one that couldn't be told.
    pub game_version: Option<String>,
    pub loader: Loader,
    pub loader_version: Option<String>,
    /// Where its game runs: saves, mods, options.txt.
    pub game_dir: PathBuf,
    pub icon: Option<String>,
    /// Unix time in milliseconds.
    pub last_played: Option<i64>,
    pub memory_mb: Option<u32>,
    pub worlds: Vec<FoundWorld>,
    pub mods: usize,
    pub packs: usize,
    pub screenshots: usize,
    pub servers: usize,
    pub settings: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundWorld {
    pub folder: String,
    pub name: String,
    pub last_played: Option<i64>,
}

impl Setup {
    /// Counts what's in its game folder.
    fn counted(mut self) -> Self {
        let dir = &self.game_dir;
        let files = |folder: &str, wanted: &dyn Fn(&str) -> bool| std::fs::read_dir(dir.join(folder)).into_iter().flatten().flatten().filter(|entry| wanted(&entry.file_name().to_string_lossy().to_lowercase())).count();
        let packed = |name: &str| !name.starts_with('.') && !name.ends_with(".txt") && !name.ends_with(".json");
        self.worlds = worlds::list_info(dir).into_iter().map(|world| FoundWorld { folder: world.folder, name: world.name, last_played: world.last_played }).collect();
        self.mods = files("mods", &|name| name.ends_with(".jar") || name.ends_with(".jar.disabled"));
        self.packs = files("resourcepacks", &packed) + files("shaderpacks", &packed);
        self.screenshots = files("screenshots", &|name| name.ends_with(".png"));
        self.servers = servers::list(dir).len();
        self.settings = dir.join("options.txt").is_file();
        self.last_played = self.last_played.filter(|at| *at > 0).or_else(|| self.worlds.iter().filter_map(|world| world.last_played).max());
        self
    }

    /// Whether there's anything of the player's in it.
    fn holds_something(&self) -> bool {
        !self.worlds.is_empty() || self.mods + self.packs + self.screenshots + self.servers > 0 || self.settings
    }
}

/// Every launcher on this computer that Wisp knows, with what's in it.
pub fn find(places: &Places) -> Vec<Launcher> {
    let mut found: Vec<Launcher> = Vec::new();
    for kind in Kind::KNOWN {
        let shares = matches!(kind, Kind::Official | Kind::SkLauncher | Kind::TLauncher | Kind::Lunar | Kind::Feather);
        for folder in places.of(kind) {
            if !folder.is_dir() || (shares && !places.has(kind, &folder)) {
                continue;
            }
            let folder = folder.canonicalize().unwrap_or(folder);
            let id = format!("{}:{}", serde_json::to_value(kind).ok().and_then(|kind| kind.as_str().map(str::to_string)).unwrap_or_default(), folder.display());
            if found.iter().any(|launcher| launcher.id == id) {
                continue;
            }
            let same_as = found.iter().find(|launcher| launcher.folder == folder).map(|launcher| launcher.id.clone());
            let setups = if same_as.is_some() { Vec::new() } else { read::setups(kind, &folder) };
            let icon = icon::of(kind, places);
            // Others make Minecraft's own folder too: empty, and without the launcher itself, it
            // isn't here.
            if kind == Kind::Official && setups.is_empty() && icon.is_none() {
                continue;
            }
            found.push(Launcher { id, kind, name: kind.name().into(), icon, folder, same_as, setups });
        }
    }
    found
}

/// What's in a folder the player picked: a launcher's own, one instance of it, or a game folder.
pub fn look_in(folder: &Path) -> Option<Launcher> {
    let folder = folder.canonicalize().ok()?;
    let mut setups = read::any(&folder);
    let mut seen = std::collections::HashSet::new();
    setups.retain(|setup| seen.insert(setup.game_dir.clone()));
    let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| Kind::Folder.name().into());
    (!setups.is_empty()).then(|| Launcher { id: format!("folder:{}", folder.display()), kind: Kind::Folder, name, folder, icon: None, same_as: None, setups })
}

#[cfg(test)]
mod tests;
