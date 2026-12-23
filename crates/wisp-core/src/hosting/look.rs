//! How a server looks in every player's Multiplayer list: its picture (`server-icon.png`, which the
//! server hands to anyone who asks how it is) and the letters Minecraft writes its message in. Those
//! letters come out of the player's own copy of the game, so Wisp's preview matches it to the pixel
//! without Wisp carrying any of Mojang's files.

use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::imageops::FilterType;
use serde::Serialize;
use serde_json::Value;

/// The file a server reads its picture from when it starts.
pub const ICON_FILE: &str = "server-icon.png";
/// The only size the game takes.
const ICON_SIDE: u32 = 64;
const PNG_URL: &str = "data:image/png;base64,";

/// A picture as the page shows it.
pub fn png_url(png: &[u8]) -> String {
    format!("{PNG_URL}{}", STANDARD.encode(png))
}

/// Any picture (PNG, JPEG or WebP) as a server's icon: cut square around its middle and made 64 by
/// 64. Small pictures are pixel art, so their squares stay sharp.
pub fn icon_from(picture: &Path) -> Result<Vec<u8>, String> {
    const UNREAD: &str = "That picture couldn't be read. Pick a PNG, JPEG or WebP.";
    let image = image::ImageReader::open(picture).and_then(|reader| reader.with_guessed_format()).map_err(|_| UNREAD)?.decode().map_err(|_| UNREAD)?;
    let filter = if image.width().max(image.height()) <= ICON_SIDE { FilterType::Nearest } else { FilterType::Lanczos3 };
    encode(&image.resize_to_fill(ICON_SIDE, ICON_SIDE, filter))
}

fn encode(image: &image::DynamicImage) -> Result<Vec<u8>, String> {
    let mut png = std::io::Cursor::new(Vec::new());
    image.to_rgba8().write_to(&mut png, image::ImageFormat::Png).map_err(|error| error.to_string())?;
    Ok(png.into_inner())
}

/// The server's picture, if it has one the game would take.
pub fn icon_of(dir: &Path) -> Option<Vec<u8>> {
    let png = std::fs::read(dir.join(ICON_FILE)).ok()?;
    let size = image::ImageReader::new(std::io::Cursor::new(&png)).with_guessed_format().ok()?.into_dimensions().ok()?;
    (size == (ICON_SIDE, ICON_SIDE)).then_some(png)
}

/// Gives the server the picture the page sends (as a PNG data URL), or takes it away.
pub fn set_icon(dir: &Path, icon: Option<&str>) -> Result<(), String> {
    let file = dir.join(ICON_FILE);
    let Some(icon) = icon else {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(format!("Couldn't take the icon away: {error}")),
            _ => Ok(()),
        };
    };
    const BROKEN: &str = "That icon couldn't be read. Pick it again.";
    let png = icon.strip_prefix(PNG_URL).filter(|data| data.len() < 1_000_000).and_then(|data| STANDARD.decode(data).ok()).ok_or(BROKEN)?;
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png).map_err(|_| BROKEN)?;
    let image = if (image.width(), image.height()) == (ICON_SIDE, ICON_SIDE) { image } else { image.resize_to_fill(ICON_SIDE, ICON_SIDE, FilterType::Lanczos3) };
    // Written whole, then put in place: a server starting right now never reads half a picture.
    let temp = dir.join(format!("{ICON_FILE}.tmp"));
    std::fs::write(&temp, encode(&image)?).and_then(|()| std::fs::rename(&temp, &file)).map_err(|error| format!("Couldn't save the icon: {error}"))
}

// ── Minecraft's letters ──

/// One picture of letters, in rows, as the game's font files describe it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LetterSheet {
    /// A PNG data URL.
    pub png: String,
    /// How tall a letter is drawn, in the game's pixels.
    pub height: u32,
    /// How far its top is above the line the letters stand on.
    pub ascent: i32,
    /// What's in the picture: a row of letters for each row of squares ("\0" where there's none).
    pub rows: Vec<String>,
}

/// What the preview draws with, out of a copy of the game on this computer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameLetters {
    pub sheets: Vec<LetterSheet>,
    /// The picture the game gives a server that has none.
    pub no_icon: Option<String>,
}

/// The letters from the version a server runs if it's here, or else the newest copy of the game that
/// has them. `versions` is the game's folder of versions. None when no copy is here yet.
pub fn game_letters(versions: &Path, prefer: Option<&str>) -> Option<GameLetters> {
    let mut jars: Vec<(bool, std::time::SystemTime, PathBuf)> = std::fs::read_dir(versions)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let id = entry.file_name().into_string().ok()?;
            let jar = entry.path().join(format!("{id}.jar"));
            let changed = jar.metadata().ok().filter(|meta| meta.is_file())?.modified().unwrap_or(std::time::UNIX_EPOCH);
            Some((prefer == Some(id.as_str()), changed, jar))
        })
        .collect();
    jars.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)));
    jars.iter().find_map(|(_, _, jar)| letters_in(jar))
}

type Jar = zip::ZipArchive<std::io::BufReader<std::fs::File>>;

fn file_in(jar: &mut Jar, name: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    jar.by_name(name).ok()?.take(4 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// "minecraft:font/ascii.png" as a path under the game's assets, inside `folder`.
fn asset(id: &str, folder: &str) -> Option<String> {
    let (space, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let plain = |text: &str| !text.is_empty() && !text.contains("..") && text.chars().all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c));
    (plain(space) && plain(path)).then(|| format!("assets/{space}/{folder}/{path}"))
}

fn letters_in(path: &Path) -> Option<GameLetters> {
    let mut jar = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(path).ok()?)).ok()?;
    let mut sheets = Vec::new();
    collect(&mut jar, "minecraft:default", &mut sheets, 0);
    if sheets.is_empty() {
        // Before 1.13 the letters were always the same squares, with no file to say so.
        let png = file_in(&mut jar, "assets/minecraft/textures/font/ascii.png")?;
        let rows = (0..16u8).map(|row| (0..16u8).map(|column| char::from(row * 16 + column)).map(|c| if c == ' ' || c.is_ascii_graphic() { c } else { '\0' }).collect()).collect();
        sheets.push(LetterSheet { png: png_url(&png), height: 8, ascent: 7, rows });
    }
    // Plain letters are the least a message needs.
    if !sheets.iter().any(|sheet| sheet.rows.iter().any(|row| row.contains('A'))) {
        return None;
    }
    let no_icon = file_in(&mut jar, "assets/minecraft/textures/misc/unknown_server.png").map(|png| png_url(&png));
    Some(GameLetters { sheets, no_icon })
}

/// The pictures of letters a font file names, and those of the files it points at, in the order the
/// game looks through them. Its other kinds (spaces, the big Unicode fallback) are the page's to
/// fill in.
fn collect(jar: &mut Jar, font: &str, sheets: &mut Vec<LetterSheet>, depth: usize) {
    if depth > 4 || sheets.len() > 16 {
        return;
    }
    let Some(definition) = asset(font, "font").and_then(|path| file_in(jar, &format!("{path}.json"))).and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) else {
        return;
    };
    for provider in definition.get("providers").and_then(Value::as_array).into_iter().flatten() {
        let text = |key: &str| provider.get(key).and_then(Value::as_str);
        match text("type") {
            Some("reference") => {
                if let Some(id) = text("id") {
                    let id = id.to_string();
                    collect(jar, &id, sheets, depth + 1);
                }
            }
            Some("bitmap") => {
                let rows: Vec<String> = provider.get("chars").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
                let Some(png) = text("file").and_then(|id| asset(id, "textures")).and_then(|path| file_in(jar, &path)) else { continue };
                if rows.is_empty() {
                    continue;
                }
                let number = |key: &str| provider.get(key).and_then(Value::as_i64);
                sheets.push(LetterSheet {
                    png: png_url(&png),
                    height: number("height").and_then(|height| u32::try_from(height).ok()).unwrap_or(8),
                    ascent: number("ascent").and_then(|ascent| i32::try_from(ascent).ok()).unwrap_or(7),
                    rows,
                });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-look-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn size(png: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(png).unwrap();
        (image.width(), image.height())
    }

    #[test]
    fn any_picture_becomes_a_servers_icon() {
        let dir = folder("icon");
        // A wide one is cut square around its middle: red sides, green middle.
        let wide = image::RgbImage::from_fn(300, 100, |x, _| if (100..200).contains(&x) { image::Rgb([0, 200, 0]) } else { image::Rgb([200, 0, 0]) });
        // Named as a PNG but really a JPEG, as pictures off the web often are.
        wide.save_with_format(dir.join("wide.png"), image::ImageFormat::Jpeg).unwrap();
        let icon = icon_from(&dir.join("wide.png")).unwrap();
        assert_eq!(size(&icon), (64, 64));
        let middle = image::load_from_memory(&icon).unwrap().to_rgb8();
        assert!(middle.get_pixel(2, 32)[1] > 150 && middle.get_pixel(61, 32)[1] > 150);

        // Pixel art keeps its squares: only its own two colours.
        let art = image::RgbImage::from_fn(16, 16, |x, y| if (x + y) % 2 == 0 { image::Rgb([255, 255, 255]) } else { image::Rgb([0, 0, 0]) });
        art.save(dir.join("art.png")).unwrap();
        let icon = image::load_from_memory(&icon_from(&dir.join("art.png")).unwrap()).unwrap().to_rgb8();
        assert!(icon.pixels().all(|pixel| pixel[0] == 0 || pixel[0] == 255));

        std::fs::write(dir.join("not.png"), "words").unwrap();
        assert!(icon_from(&dir.join("not.png")).unwrap_err().contains("couldn't be read"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_servers_icon_is_set_read_and_taken_away() {
        let dir = folder("set");
        assert_eq!(icon_of(&dir), None);
        let art = image::RgbaImage::from_pixel(64, 64, image::Rgba([10, 20, 30, 128]));
        art.save(dir.join("art.png")).unwrap();
        let url = png_url(&std::fs::read(dir.join("art.png")).unwrap());
        set_icon(&dir, Some(&url)).unwrap();
        let saved = icon_of(&dir).unwrap();
        assert_eq!(image::load_from_memory(&saved).unwrap().to_rgba8(), art);
        assert!(!dir.join("server-icon.png.tmp").exists());

        // What isn't a picture changes nothing.
        for broken in ["", "data:image/png;base64,AAAA", "https://example.com/icon.png", "data:text/html;base64,AAAA"] {
            assert!(set_icon(&dir, Some(broken)).is_err());
        }
        assert_eq!(icon_of(&dir).unwrap(), saved);

        set_icon(&dir, None).unwrap();
        assert_eq!(icon_of(&dir), None);
        set_icon(&dir, None).unwrap();

        // The game refuses any other size, so one put there by hand counts as none.
        image::RgbImage::new(128, 128).save(dir.join(ICON_FILE)).unwrap();
        assert_eq!(icon_of(&dir), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn jar(versions: &Path, id: &str, files: &[(&str, &[u8])]) {
        std::fs::create_dir_all(versions.join(id)).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(versions.join(id).join(format!("{id}.jar"))).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn letters_come_from_the_players_own_game() {
        let versions = folder("letters");
        assert_eq!(game_letters(&versions, None), None);
        assert_eq!(game_letters(&versions.join("nowhere"), None), None);

        // As 26.3 lays them out: a file pointing at others.
        jar(
            &versions,
            "26.3",
            &[
                ("assets/minecraft/font/default.json", br#"{"providers":[{"type":"reference","id":"minecraft:include/space"},{"type":"reference","id":"minecraft:include/default","filter":{"uniform":false}},{"type":"reference","id":"minecraft:include/gone"},{"type":"reference","id":"minecraft:default"}]}"#),
                ("assets/minecraft/font/include/space.json", br#"{"providers":[{"type":"space","advances":{" ":4}}]}"#),
                (
                    "assets/minecraft/font/include/default.json",
                    r#"{"providers":[{"type":"bitmap","file":"minecraft:font/accented.png","height":12,"ascent":10,"chars":["éè"]},{"type":"bitmap","file":"minecraft:font/ascii.png","ascent":7,"chars":["AB","ab"]},{"type":"bitmap","file":"minecraft:../../secret.png","ascent":7,"chars":["x"]}]}"#.as_bytes(),
                ),
                ("assets/minecraft/textures/font/accented.png", b"accented"),
                ("assets/minecraft/textures/font/ascii.png", b"ascii"),
                ("assets/minecraft/textures/misc/unknown_server.png", b"grey"),
            ],
        );
        let letters = game_letters(&versions, None).unwrap();
        // The file points at itself too: read again up to a point, never for ever.
        assert_eq!(letters.sheets[0], LetterSheet { png: png_url(b"accented"), height: 12, ascent: 10, rows: vec!["éè".into()] });
        assert_eq!(letters.sheets[1], LetterSheet { png: png_url(b"ascii"), height: 8, ascent: 7, rows: vec!["AB".into(), "ab".into()] });
        assert_eq!(letters.no_icon, Some(png_url(b"grey")));
        assert!(!letters.sheets.iter().any(|sheet| sheet.rows == ["x"]));

        // An old version has only the picture; the server's own version is the one used.
        jar(&versions, "1.8.9", &[("assets/minecraft/textures/font/ascii.png", b"old")]);
        let old = game_letters(&versions, Some("1.8.9")).unwrap();
        assert_eq!((old.sheets.len(), old.sheets[0].png.clone(), old.no_icon), (1, png_url(b"old"), None));
        assert_eq!(old.sheets[0].rows[4], "@ABCDEFGHIJKLMNO");
        assert_eq!(old.sheets[0].rows[2].chars().next(), Some(' '));
        assert!(old.sheets[0].rows[0].chars().all(|c| c == '\0'));

        // A version with no letters in it (a server's jar, a broken one) is passed over.
        jar(&versions, "broken", &[("readme.txt", b"hello")]);
        std::fs::create_dir_all(versions.join("halfway")).unwrap();
        std::fs::write(versions.join("halfway/halfway.jar"), b"not a jar").unwrap();
        assert!(game_letters(&versions, Some("broken")).is_some());
        assert!(game_letters(&versions, Some("halfway")).is_some());
        std::fs::remove_dir_all(versions).unwrap();
    }
}
