//! Java for servers on this phone. Mojang makes none for Android, so it comes from Termux, the
//! project that builds everyday programs for Android: straight from its own site, each package
//! checked against the listing there. Android runs only programs that came with an app, so what
//! starts it is Wisp's own (`phone/android/starter`), which loads this Java as a library.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};
use wisp_core::HttpClient;
use wisp_core::launch::LaunchUpdate;
use wisp_core::steady::{self, Going, Patience};

use super::{blocking, now_ms};

const SITE: &str = "https://packages.termux.dev/apt/termux-main/";
const LISTING: &str = "dists/stable/main/binary-aarch64/Packages";
/// Java itself, and the libraries it needs beside it.
const PACKAGES: [&str; 7] = ["openjdk-25", "libandroid-shmem", "libandroid-spawn", "libiconv", "zlib", "libc++", "ca-certificates-java"];
/// Written last, so a Java that's half there is fetched again.
const WHOLE: &str = "whole";
/// Room it needs while it's being put in.
const ROOM: u64 = 500 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Package {
    file: String,
    size: u64,
    sha256: String,
}

fn folder(root: &Path) -> PathBuf {
    root.join("java")
}

/// Makes sure Java is here, fetching it the first time.
pub async fn ready(_client: &HttpClient, root: &Path, starter: &Path, report: &(dyn Fn(LaunchUpdate) + Send + Sync)) -> Result<(), String> {
    if !starter.is_file() {
        return Err("This copy of Wisp can't run servers on this phone.".into());
    }
    let _ = std::fs::create_dir_all(root.join("tmp"));
    if cfg!(not(target_os = "android")) || folder(root).join(WHOLE).is_file() {
        return Ok(());
    }
    if wisp_core::device::free_space(root).is_some_and(|free| free < ROOM) {
        return Err("There isn't enough room on this phone: a server needs about 1 GB free to begin with.".into());
    }
    let listing = steady::fetch(&format!("{SITE}{LISTING}"), Patience::on_a_phone(), &mut |_| {}).await.map_err(|error| format!("Couldn't look for Java: {error}."))?;
    let packages = packages(&String::from_utf8_lossy(&listing))?;
    let total: u64 = packages.iter().map(|package| package.size).sum();
    // Put together beside the real place, then moved there in one go.
    let making = root.join(format!("java-{}", now_ms()));
    let result = fetch_all(&packages, total, &making, report).await;
    if let Err(problem) = result {
        let _ = std::fs::remove_dir_all(&making);
        return Err(problem);
    }
    let place = folder(root);
    let _ = std::fs::remove_dir_all(&place);
    std::fs::write(making.join(WHOLE), b"").and_then(|()| std::fs::rename(&making, &place)).map_err(|error| format!("Couldn't put Java in its place: {error}"))
}

async fn fetch_all(packages: &[Package], total: u64, making: &Path, report: &(dyn Fn(LaunchUpdate) + Send + Sync)) -> Result<(), String> {
    let mut before = 0;
    for (at, package) in packages.iter().enumerate() {
        let mut said = 0;
        let bytes = steady::fetch(&format!("{SITE}{}", package.file), Patience::on_a_phone(), &mut |going| {
            let (Going::Connecting { done, .. } | Going::Got { done, .. }) = going;
            if done == 0 || done < said || done - said > 512 * 1024 {
                said = done;
                report(LaunchUpdate::Downloading { done_bytes: before + done, total_bytes: total, done_files: at as u64, total_files: packages.len() as u64 });
            }
        })
        .await
        .map_err(|error| format!("Couldn't download Java: {error}."))?;
        before += package.size;
        if at == 0 {
            report(LaunchUpdate::Installing { loader: "Java".into() });
        }
        let (package, making) = (package.clone(), making.to_path_buf());
        blocking(move || {
            if hex(&Sha256::digest(&bytes)) != package.sha256 {
                return Err("Java arrived damaged. Try again.".into());
            }
            unpack(&bytes, &making).map_err(|error| format!("Couldn't unpack Java: {error}"))
        })
        .await?;
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Finds what's needed in the site's listing.
fn packages(listing: &str) -> Result<Vec<Package>, String> {
    let mut found = HashMap::new();
    for entry in listing.split("\n\n") {
        let field = |name: &str| entry.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(": "));
        if let (Some(name), Some(file), Some(size), Some(sha256)) = (field("Package"), field("Filename"), field("Size").and_then(|size| size.parse().ok()), field("SHA256")) {
            found.insert(name, Package { file: file.to_string(), size, sha256: sha256.to_ascii_lowercase() });
        }
    }
    PACKAGES.iter().map(|name| found.remove(name).filter(|package| !package.file.contains("..")).ok_or_else(|| "Java for phones isn't where Wisp looks for it any more. A newer Wisp may know where it went.".to_string())).collect()
}

/// Takes the files out of a package (a Debian one: an `ar` of tars) and puts what's needed in place.
fn unpack(package: &[u8], into: &Path) -> std::io::Result<()> {
    let data = member(package, "data.tar.xz").ok_or_else(|| std::io::Error::other("it isn't packed the way it used to be"))?;
    let mut files = tar::Archive::new(lzma_rust2::XzReader::new(data, true));
    for entry in files.entries()? {
        let mut entry = entry?;
        let Some(place) = place_of(&entry.path()?) else { continue };
        let target = into.join(place);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match entry.header().entry_type() {
            tar::EntryType::Regular => {
                let mut file = std::fs::File::create(&target)?;
                std::io::copy(&mut entry.by_ref(), &mut file)?;
            }
            // Only from one name to another in the same folder ("libz.so" to "libz.so.1").
            #[cfg(unix)]
            tar::EntryType::Symlink => {
                if let Some(link) = entry.link_name()?
                    && link.components().count() == 1
                    && matches!(link.components().next(), Some(Component::Normal(_)))
                {
                    let _ = std::fs::remove_file(&target);
                    std::os::unix::fs::symlink(link, &target)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// One file of an `ar` archive.
fn member<'a>(archive: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let mut rest = archive.strip_prefix(b"!<arch>\n")?;
    while rest.len() >= 60 {
        let (header, body) = rest.split_at(60);
        let field = |from: usize, to: usize| std::str::from_utf8(&header[from..to]).ok().map(str::trim);
        let size: usize = field(48, 58)?.parse().ok()?;
        let content = body.get(..size)?;
        if field(0, 16)?.trim_end_matches('/') == name {
            return Some(content);
        }
        rest = body.get(size + size % 2..)?;
    }
    None
}

/// Where a package's file goes: Java under `home`, the libraries under `libs`. What only people
/// writing programs need stays out (it's more than half of it).
fn place_of(path: &Path) -> Option<PathBuf> {
    let parts: Vec<&str> = path.components().filter_map(|part| if let Component::Normal(part) = part { part.to_str() } else { None }).collect();
    if path.components().any(|part| part == Component::ParentDir) {
        return None;
    }
    if parts.ends_with(&["java", "cacerts"]) {
        return Some(Path::new("home/lib/security/cacerts").to_path_buf());
    }
    if let Some(at) = parts.iter().position(|part| part.starts_with("java-") && part.ends_with("-openjdk")) {
        let inside = &parts[at + 1..];
        let wanted = match inside {
            ["conf" | "legal", ..] | ["release"] => true,
            ["lib", "security", "cacerts"] | ["lib", "ct.sym" | "src.zip" | "classlist" | "jexec" | "jspawnhelper"] => false,
            ["lib", ..] => true,
            _ => false,
        };
        return wanted.then(|| Path::new("home").join(inside.iter().collect::<PathBuf>()));
    }
    match parts.as_slice() {
        [.., "usr", "lib", name] if name.contains(".so") => Some(Path::new("libs").join(name)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_its_packages_in_the_listing() {
        let listing: String = PACKAGES.iter().map(|name| format!("Package: {name}\nVersion: 1\nFilename: pool/{name}.deb\nSize: 12\nSHA256: AB12\nDescription: x\n\n")).collect();
        let found = packages(&format!("Package: zsh\nFilename: pool/zsh.deb\nSize: 1\nSHA256: 00\n\n{listing}")).unwrap();
        assert_eq!(found[0], Package { file: "pool/openjdk-25.deb".into(), size: 12, sha256: "ab12".into() });
        assert_eq!(found.len(), PACKAGES.len());
        assert!(packages("Package: zsh\nFilename: a\nSize: 1\nSHA256: 00\n").is_err());
    }

    #[test]
    fn keeps_what_a_server_needs() {
        let at = |path: &str| place_of(Path::new(path)).map(|place| place.to_string_lossy().into_owned());
        let java = "./data/data/com.termux/files/usr/lib/jvm/java-25-openjdk";
        assert_eq!(at(&format!("{java}/lib/server/libjvm.so")).as_deref(), Some("home/lib/server/libjvm.so"));
        assert_eq!(at(&format!("{java}/conf/security/java.security")).as_deref(), Some("home/conf/security/java.security"));
        assert_eq!(at(&format!("{java}/jmods/java.base.jmod")), None);
        assert_eq!(at(&format!("{java}/lib/security/cacerts")), None);
        assert_eq!(at("./data/data/com.termux/files/usr/etc/tls/certs/java/cacerts").as_deref(), Some("home/lib/security/cacerts"));
        assert_eq!(at("./data/data/com.termux/files/usr/lib/libz.so.1").as_deref(), Some("libs/libz.so.1"));
        assert_eq!(at("./data/data/com.termux/files/usr/lib/pkgconfig/zlib.pc"), None);
        assert_eq!(at("../usr/lib/libz.so"), None);
    }

    #[test]
    fn reads_an_archive() {
        let mut archive = b"!<arch>\n".to_vec();
        for (name, body) in [("debian-binary", &b"2.0"[..]), ("data.tar.xz", b"here")] {
            archive.extend(format!("{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", 0, 0, 0, 100_644, body.len()).bytes());
            archive.extend(body);
            archive.extend(std::iter::repeat_n(b'\n', body.len() % 2));
        }
        assert_eq!(member(&archive, "data.tar.xz"), Some(&b"here"[..]));
        assert_eq!(member(&archive, "control.tar.xz"), None);
        assert_eq!(member(b"nonsense", "data.tar.xz"), None);
    }

    /// The real packages, when they're here: `WISP_TERMUX=<folder of .deb files> cargo test -- --ignored`.
    #[test]
    #[ignore = "needs the packages"]
    fn unpacks_the_real_java() {
        let from = PathBuf::from(std::env::var("WISP_TERMUX").unwrap());
        let into = std::env::temp_dir().join(format!("wisp-java-{}", std::process::id()));
        for name in PACKAGES {
            if let Ok(bytes) = std::fs::read(from.join(format!("{name}.deb"))) {
                unpack(&bytes, &into).unwrap();
            }
        }
        for file in ["home/lib/libjli.so", "home/lib/server/libjvm.so", "home/lib/modules", "home/lib/security/cacerts", "libs/libz.so.1", "libs/libandroid-spawn.so"] {
            assert!(into.join(file).is_file(), "{file} is missing");
        }
        std::fs::remove_dir_all(into).unwrap();
    }
}
