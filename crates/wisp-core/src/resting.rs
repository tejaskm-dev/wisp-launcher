//! Resting an instance: the mods and packs Wisp can download again make room, everything else
//! (worlds, settings, configs, screenshots, files added by hand) stays, and the next Play brings
//! the same files back to the byte.
//!
//! `resting.json` lists what was put away and is written before anything is deleted, so whatever
//! happens in between, waking restores it. Its being there is what makes an instance a resting
//! one; the short note in the instance's own file is for showing it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::HttpClient;
use crate::instances::{GAME_DIR, InstanceError, InstanceStore};
use crate::inventory::{Scan, without_disabled};
use crate::launch::{Download, DownloadError, Progress};
use crate::modrinth;

const RECORD: &str = "resting.json";
/// Made again by the loader or by Wisp at the next start.
const MADE_AGAIN: [&str; 3] = ["minecraft/.fabric", "minecraft/.quilt", "class-cache"];
/// Files asked about in one request.
const PER_REQUEST: usize = 400;

/// On a resting instance: since when, and what comes back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resting {
    /// Unix milliseconds.
    pub since: i64,
    pub files: u32,
    /// Of those, the mods that are turned on.
    pub mods: u32,
    /// What bringing them back downloads at most.
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Parked {
    /// In the game folder, `.disabled` and all.
    path: String,
    name: String,
    url: String,
    sha1: String,
    size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Record {
    files: Vec<Parked>,
}

/// What resting did.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rested {
    pub freed: u64,
    pub files: u32,
    /// Mods and packs that stayed because Modrinth doesn't have them.
    pub kept: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum RestError {
    #[error("There's nothing here Wisp could download again, so resting it would free nothing.")]
    Nothing,
    #[error("Wisp couldn't check with Modrinth that it can get these mods back. Try again when you're online.")]
    Unchecked(#[source] crate::Error),
    #[error("Couldn't bring this pack's mods back. Check your connection and try again. ({0})")]
    Download(#[from] DownloadError),
    #[error(transparent)]
    Instance(#[from] InstanceError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Whether an instance's files are put away (or were being, or are only partly back).
pub fn is_resting(instance_dir: &Path) -> bool {
    instance_dir.join(RECORD).is_file()
}

fn record(instance_dir: &Path) -> Record {
    std::fs::read(instance_dir.join(RECORD)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn write(instance_dir: &Path, record: &Record) -> std::io::Result<()> {
    crate::disk::write(&instance_dir.join(RECORD), &serde_json::to_vec(record).map_err(std::io::Error::other)?)
}

/// Puts an instance's downloadable files away. Modrinth is asked about every one first: only what
/// it serves today goes.
pub async fn rest(client: &HttpClient, store: &InstanceStore, id: &str, scan: &Scan, now: i64) -> Result<Rested, RestError> {
    let dir = store.dir_of(id).ok_or(InstanceError::NotFound)?;
    let files = scan.loose_files();
    let hashes: Vec<String> = files.iter().map(|file| file.sha1.clone()).collect();
    let mut served = std::collections::HashMap::new();
    for part in hashes.chunks(PER_REQUEST) {
        for (sha1, version) in modrinth::versions_by_hashes(client, part).await.map_err(RestError::Unchecked)? {
            if let Some(file) = version.files.iter().find(|file| file.sha1.as_deref().is_some_and(|found| found.eq_ignore_ascii_case(&sha1))) {
                served.insert(sha1.to_ascii_lowercase(), file.url.clone());
            }
        }
    }
    let (mut parked, mut kept, mut mods) = (Vec::new(), Vec::new(), 0);
    for file in files {
        match served.get(&file.sha1.to_ascii_lowercase()) {
            Some(url) => {
                mods += u32::from(file.path.starts_with("mods/") && without_disabled(&file.path) == file.path);
                parked.push(Parked { path: file.path, name: file.name, url: url.clone(), sha1: file.sha1, size: file.size });
            }
            None => kept.push(file.name),
        }
    }
    if parked.is_empty() {
        return Err(RestError::Nothing);
    }
    let note = Resting { since: now, files: parked.len() as u32, mods, size: parked.iter().map(|file| file.size).sum() };
    let going: Vec<PathBuf> = parked.iter().map(|file| dir.join(GAME_DIR).join(&file.path)).chain(MADE_AGAIN.iter().map(|folder| dir.join(folder))).collect();
    let files = note.files;
    write(&dir, &Record { files: parked })?;
    store.update(id, |instance| instance.resting = Some(note))?;
    let freed = tokio::task::spawn_blocking(move || {
        let freed = crate::cleanup::freed_by(&going);
        for path in &going {
            // One that won't go (another game has it open, on Windows) is simply still there.
            let _ = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
        }
        freed.saturating_sub(crate::cleanup::freed_by(&going))
    })
    .await
    .unwrap_or_default();
    Ok(Rested { freed, files, kept })
}

/// Brings a resting instance's files back, from another instance here that has them or from
/// Modrinth. Files that are gone from Modrinth since are left out, and returned by name. Does
/// nothing to an instance that isn't resting.
pub async fn wake(client: &HttpClient, store: &InstanceStore, id: &str, concurrency: usize, progress: &Arc<Progress>) -> Result<Vec<String>, RestError> {
    let dir = store.dir_of(id).ok_or(InstanceError::NotFound)?;
    let mut lost = Vec::new();
    if is_resting(&dir) {
        let game_dir = dir.join(GAME_DIR);
        let mut wanted: Vec<Parked> = record(&dir).files;
        loop {
            // One the player put back meanwhile (turned on or off, even) is theirs.
            wanted.retain(|file| {
                let on = without_disabled(&file.path);
                !game_dir.join(on).exists() && !game_dir.join(format!("{on}.disabled")).exists()
            });
            let downloads = wanted
                .iter()
                .filter_map(|file| Some(Download { url: file.url.clone(), path: crate::content::safe_join(&game_dir, &file.path)?, sha1: Some(file.sha1.clone()), size: Some(file.size), executable: false }))
                .collect();
            match crate::share::fetch(client, &dir, downloads, concurrency, progress).await {
                Ok(()) => break,
                Err(DownloadError::Status { url, status: 404 | 410 }) => {
                    let gone = wanted.iter().position(|file| file.url == url).map(|index| wanted.remove(index));
                    let Some(gone) = gone else { break };
                    lost.push(gone.name);
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
    // The note goes first: with the list still there, a stop here only means looking again.
    if store.get(id).is_some_and(|instance| instance.resting.is_some()) {
        store.update(id, |instance| instance.resting = None)?;
    }
    match std::fs::remove_file(dir.join(RECORD)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        _ => Ok(lost),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instances::{Loader, NewInstance};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Serves the same bytes for every path but `/gone`.
    async fn serve(bytes: &'static [u8]) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = vec![0; 2048];
                let read = stream.read(&mut request).await.unwrap_or(0);
                let missing = String::from_utf8_lossy(&request[..read]).starts_with("GET /gone");
                let head = if missing { "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_string() } else { format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", bytes.len()) };
                let _ = stream.write_all(head.as_bytes()).await;
                if !missing {
                    let _ = stream.write_all(bytes).await;
                }
            }
        });
        address
    }

    #[tokio::test]
    async fn wakes_with_the_same_files_and_the_players_own() {
        let root = std::env::temp_dir().join(format!("wisp-resting-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = InstanceStore::new(root.join("instances"));
        let made = store.create(NewInstance { name: "Pack".into(), game_version: "26.3".into(), loader: Loader::Fabric, loader_version: None, icon: None }, None, 1).unwrap();
        let (dir, game) = (store.dir_of(&made.id).unwrap(), store.game_dir(&made.id).unwrap());
        std::fs::create_dir_all(game.join("mods")).unwrap();
        std::fs::write(game.join("mods/mine.jar"), b"by hand").unwrap();
        // Turned on by the player while it rested: left as it is.
        std::fs::write(game.join("mods/menu.jar"), b"another build").unwrap();

        let address = serve(b"the mod").await;
        let sha1 = crate::launch::hex(&<sha1::Sha1 as sha1::Digest>::digest(b"the mod"));
        let parked = |path: &str, at: &str| Parked { path: path.into(), name: path.trim_start_matches("mods/").into(), url: format!("{address}{at}"), sha1: sha1.clone(), size: 7 };
        write(&dir, &Record { files: vec![parked("mods/sodium.jar", "/a"), parked("mods/zoom.jar.disabled", "/b"), parked("mods/menu.jar.disabled", "/c"), parked("mods/old.jar", "/gone")] }).unwrap();
        store.update(&made.id, |instance| instance.resting = Some(Resting { since: 5, files: 4, mods: 2, size: 28 })).unwrap();

        let client = crate::http_client().unwrap();
        let lost = wake(&client, &store, &made.id, 1, &Arc::default()).await.unwrap();
        assert_eq!(lost, ["old.jar"]);
        assert_eq!(std::fs::read(game.join("mods/sodium.jar")).unwrap(), b"the mod");
        assert!(game.join("mods/zoom.jar.disabled").is_file() && !game.join("mods/zoom.jar").exists() && !game.join("mods/menu.jar.disabled").exists());
        assert_eq!(std::fs::read(game.join("mods/menu.jar")).unwrap(), b"another build");
        assert_eq!(std::fs::read(game.join("mods/mine.jar")).unwrap(), b"by hand");
        assert!(!is_resting(&dir) && store.get(&made.id).unwrap().resting.is_none());
        // Awake already: nothing happens.
        assert!(wake(&client, &store, &made.id, 1, &Arc::default()).await.unwrap().is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn stays_resting_while_its_files_cant_be_fetched() {
        let root = std::env::temp_dir().join(format!("wisp-resting-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = InstanceStore::new(root.join("instances"));
        let made = store.create(NewInstance { name: "Pack".into(), game_version: "26.3".into(), loader: Loader::Fabric, loader_version: None, icon: None }, None, 1).unwrap();
        let dir = store.dir_of(&made.id).unwrap();
        write(&dir, &Record { files: vec![Parked { path: "mods/a.jar".into(), name: "a".into(), url: "http://127.0.0.1:9/a".into(), sha1: "0".repeat(40), size: 1 }] }).unwrap();
        let result = wake(&crate::http_client().unwrap(), &store, &made.id, 1, &Arc::default()).await;
        assert!(matches!(result, Err(RestError::Download(_))));
        assert!(is_resting(&dir));
        std::fs::remove_dir_all(root).unwrap();
    }
}
