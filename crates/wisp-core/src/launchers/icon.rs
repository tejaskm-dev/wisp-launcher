//! Pictures for launchers and instances, from this computer: Wisp ships nobody else's logo.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use base64::Engine as _;

use super::{Kind, Places};

/// Across, in pixels: a launcher's on its tile, sharp at twice the size.
const SIZE: u32 = 160;
/// An instance's: Wisp keeps it with the instance, so it stays small.
const INSTANCE: u32 = 96;

/// An instance's picture file as a small data URL.
pub fn picture(path: &Path) -> Option<String> {
    let size = std::fs::metadata(path).ok().filter(|meta| meta.is_file())?.len();
    (size < 16 << 20).then(|| small(&std::fs::read(path).ok()?, INSTANCE)).flatten()
}

fn small(bytes: &[u8], size: u32) -> Option<String> {
    let picture = image::load_from_memory(bytes).ok()?;
    let picture = if picture.width().max(picture.height()) > size { picture.resize(size, size, image::imageops::FilterType::Triangle) } else { picture };
    let mut png = Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner())))
}

/// What a launcher's app is called where apps are installed.
fn app_names(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Official => &["Minecraft", "Minecraft Launcher", "Minecraft Launcher/Content", "minecraft-launcher", "com.mojang.Minecraft"],
        Kind::Prism => &["Prism Launcher", "PrismLauncher", "org.prismlauncher.PrismLauncher"],
        Kind::PolyMc => &["PolyMC", "org.polymc.PolyMC"],
        Kind::MultiMc => &["MultiMC", "multimc"],
        Kind::Modrinth => &["Modrinth App", "ModrinthApp", "com.modrinth.ModrinthApp"],
        Kind::CurseForge => &["CurseForge", "CurseForge Windows", "curseforge"],
        Kind::AtLauncher => &["ATLauncher", "atlauncher", "com.atlauncher.ATLauncher"],
        Kind::GdLauncher => &["GDLauncher", "GDLauncher Carbon", "@gddesktop", "gdlauncher"],
        Kind::Ftb => &["FTB Electron App", "FTB App", "ftb-app"],
        Kind::SkLauncher => &["sklauncher", "SKLauncher"],
        Kind::TLauncher => &["TLauncher", "tlauncher"],
        Kind::Lunar => &["Lunar Client", "lunarclient"],
        Kind::Feather => &["Feather Launcher", "Feather Client", "Feather"],
        Kind::Folder => &[],
    }
}

/// A launcher's own icon, from the app itself.
pub fn of(kind: Kind, places: &Places) -> Option<String> {
    places.apps.iter().find_map(|apps| {
        app_names(kind).iter().find_map(|name| {
            if cfg!(target_os = "macos") {
                mac(&apps.join(format!("{name}.app")))
            } else if cfg!(windows) {
                exe_in(&apps.join(name)).and_then(|exe| small(&from_exe(&std::fs::read(exe).ok()?)?, SIZE))
            } else {
                ["256x256", "512x512", "128x128", "scalable"].iter().map(|size| apps.join("hicolor").join(size).join("apps")).chain([apps.clone()]).find_map(|folder| small(&std::fs::read(folder.join(format!("{name}.png"))).ok()?, SIZE))
            }
        })
    })
}

/// The icon a Mac app names in its Info.plist, or the only one it has.
fn mac(app: &Path) -> Option<String> {
    let contents = app.join("Contents");
    let resources = contents.join("Resources");
    let named = std::fs::read_to_string(contents.join("Info.plist")).ok().and_then(|plist| {
        let after = plist.split_once("<key>CFBundleIconFile</key>")?.1;
        let name = after.split_once("<string>")?.1.split_once("</string>")?.0.trim().to_string();
        Some(resources.join(if name.ends_with(".icns") { name } else { format!("{name}.icns") }))
    });
    let any = || std::fs::read_dir(&resources).into_iter().flatten().flatten().map(|entry| entry.path()).find(|path| path.extension().is_some_and(|kind| kind == "icns"));
    let icns = std::fs::read(named.filter(|path| path.is_file()).or_else(any)?).ok()?;
    small(from_icns(&icns)?, SIZE)
}

/// The smallest picture in an .icns that's big enough, else the biggest. (Those that are PNG; the
/// old packed ones are tiny.)
pub(super) fn from_icns(bytes: &[u8]) -> Option<&[u8]> {
    let mut found: Vec<(u32, &[u8])> = Vec::new();
    let mut at = 8;
    while let Some(head) = bytes.get(at..at + 8) {
        let length = u32::from_be_bytes(head[4..8].try_into().ok()?) as usize;
        let Some(one) = bytes.get(at + 8..at + length.max(8)) else { break };
        if one.starts_with(b"\x89PNG") && one.len() > 24 {
            found.push((u32::from_be_bytes(one[16..20].try_into().ok()?), one));
        }
        at += length.max(8);
    }
    found.sort_by_key(|(width, _)| *width);
    found.iter().find(|(width, _)| *width >= SIZE).or(found.last()).map(|(_, one)| *one)
}

/// The program in an app's folder on Windows: the one named like it, else the biggest.
fn exe_in(folder: &Path) -> Option<PathBuf> {
    let exes = |folder: &Path| -> Vec<PathBuf> { std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("exe"))).collect() };
    let mut found = exes(folder);
    found.retain(|path| !path.file_name().is_some_and(|name| name.to_string_lossy().to_lowercase().contains("unins")));
    found.into_iter().filter(|path| std::fs::metadata(path).is_ok_and(|meta| meta.len() < 400 << 20)).max_by_key(|path| std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0))
}

/// The biggest PNG among a Windows program's icons (every one since Vista has one at 256 pixels).
/// Its resources are a tree three levels deep: kind (3: icon), number, language.
pub(super) fn from_exe(bytes: &[u8]) -> Option<Vec<u8>> {
    let two = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize);
    let four = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    let pe = four(0x3c)?;
    if bytes.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let (sections, optional) = (two(pe + 6)?, two(pe + 20)?);
    let start = pe + 24;
    let folders = start + if two(start)? == 0x20b { 112 } else { 96 };
    let resources = four(folders + 2 * 8)?;
    // Where something the program names by its address in memory is in the file.
    let place = |address: usize| (0..sections).find_map(|index| {
        let section = start + optional + index * 40;
        let (size, from, at) = (four(section + 16)?, four(section + 12)?, four(section + 20)?);
        (address >= from && address < from + size).then(|| at + address - from)
    });
    let root = place(resources)?;
    let entries = |table: usize| -> Vec<(usize, usize)> {
        let count = two(table + 12).zip(two(table + 14)).map_or(0, |(named, numbered)| named + numbered).min(4096);
        (0..count).filter_map(|index| Some((four(table + 16 + index * 8)?, four(table + 20 + index * 8)?))).collect()
    };
    let inside = |offset: usize| (offset & 0x8000_0000 != 0).then_some(root + (offset & 0x7fff_ffff));
    let icons = entries(root).into_iter().find(|(kind, _)| *kind == 3).and_then(|(_, offset)| inside(offset))?;
    let mut best: Option<&[u8]> = None;
    for (_, offset) in entries(icons) {
        for (_, offset) in inside(offset).map(entries).unwrap_or_default() {
            let Some((address, size)) = four(root + offset).zip(four(root + offset + 4)) else { continue };
            let Some(one) = place(address).and_then(|at| bytes.get(at..at + size)) else { continue };
            if one.starts_with(b"\x89PNG") && best.is_none_or(|best| one.len() > best.len()) {
                best = Some(one);
            }
        }
    }
    best.map(<[u8]>::to_vec)
}
