//! Mojang sometimes fixes a version it has already released (a library with a security hole, say)
//! and keeps putting out newer builds of the Java it runs on. Wisp keeps both on disk so playing
//! never waits for the network, so it has to look for those fixes itself: quietly, between games,
//! and switching over only once everything a fix needs is here.

use std::path::Path;

use sha1::{Digest, Sha1};

use super::{
    AssetIndex, Download, Environment, GameFiles, LaunchError, Manifest, ManifestEntry,
    ResolvedLibraries, VERSION_MANIFEST, VersionJson, download, download_with_progress,
    fetch_bytes, fetch_json, hex, java,
};
use crate::HttpClient;

/// What a look for fixes brought in.
#[derive(Debug, Default, PartialEq)]
pub struct Refreshed {
    /// Minecraft versions that now use Mojang's newer files.
    pub versions: Vec<String>,
    /// Java builds that were put in, like "25.0.5".
    pub java: Vec<String>,
}

impl Refreshed {
    pub fn is_empty(&self) -> bool {
        self.versions.is_empty() && self.java.is_empty()
    }
}

/// Where Mojang lists its versions and Java builds.
struct Sources<'a> {
    versions: &'a str,
    java: &'a str,
}

/// Brings installed versions and Java up to what Mojang offers now. Anything that can't be
/// fetched stays as it is and is tried again next time. `carry_on` is asked before each piece, so
/// a game that starts meanwhile isn't slowed down.
pub async fn refresh(
    client: &HttpClient,
    files: &GameFiles,
    concurrency: usize,
    carry_on: &(dyn Fn() -> bool + Send + Sync),
) -> Refreshed {
    let sources = Sources { versions: VERSION_MANIFEST, java: java::RUNTIME_INDEX };
    refresh_from(&sources, client, files, concurrency, carry_on).await
}

async fn refresh_from(
    sources: &Sources<'_>,
    client: &HttpClient,
    files: &GameFiles,
    concurrency: usize,
    carry_on: &(dyn Fn() -> bool + Send + Sync),
) -> Refreshed {
    java::clear_replaced(&files.runtimes());
    let mut done = Refreshed::default();
    if let Ok(manifest) = fetch_json::<Manifest>(client, sources.versions).await {
        for entry in manifest.versions {
            let path = files.versions().join(&entry.id).join(format!("{}.json", entry.id));
            let Ok(saved) = std::fs::read(&path) else { continue };
            if !carry_on() {
                return done;
            }
            if hex(Sha1::digest(&saved).as_slice()).eq_ignore_ascii_case(&entry.sha1) {
                continue;
            }
            if update_version(client, files, &entry, &path, &saved, concurrency).await.is_ok() {
                done.versions.push(entry.id);
            }
        }
    }
    let runtimes = files.runtimes();
    let installed = java::installed_runtimes(&runtimes);
    if installed.is_empty() {
        return done;
    }
    if let Ok(index) = fetch_json::<java::RuntimeIndex>(client, sources.java).await {
        for runtime in installed {
            if !carry_on() {
                return done;
            }
            let update = java::update(client, &runtimes, &index, &runtime);
            if let Ok(Some(plan)) = update.await
                && fetch(client, plan.downloads.clone(), concurrency).await.is_ok()
                && plan.finish().is_ok()
            {
                done.java.push(java::plain_version(&plan.version));
            }
        }
    }
    done
}

/// Fetches a version's new file and everything it needs, then puts it in place of the old one.
async fn update_version(
    client: &HttpClient,
    files: &GameFiles,
    entry: &ManifestEntry,
    path: &Path,
    saved: &[u8],
    concurrency: usize,
) -> Result<(), LaunchError> {
    let bad = |error: serde_json::Error| LaunchError::BadVersion(error.to_string());
    let bytes = fetch_bytes(client, &entry.url, Some(&entry.sha1)).await?;
    let version: VersionJson = serde_json::from_slice(&bytes).map_err(bad)?;

    let mut downloads = ResolvedLibraries::resolve(&version.libraries, &files.libraries(), &Environment::current()).downloads;
    if let Some(downloads_listed) = &version.downloads {
        let client_jar = &downloads_listed.client;
        downloads.push(Download {
            url: client_jar.url.clone(),
            path: path.with_file_name(format!("{}.jar", entry.id)),
            sha1: client_jar.sha1.clone(),
            size: client_jar.size,
            executable: false,
        });
    }
    // The list of sounds and languages rarely changes; when it does, its files come first too.
    let before = serde_json::from_slice::<VersionJson>(saved).ok().and_then(|version| version.asset_index);
    let mut assets = None;
    if let Some(reference) = &version.asset_index
        && before.is_none_or(|before| before.sha1 != reference.sha1)
        && super::safe_id(&reference.id)
    {
        let list = fetch_bytes(client, &reference.url, Some(&reference.sha1)).await?;
        let index: AssetIndex = serde_json::from_slice(&list).map_err(bad)?;
        downloads.extend(index.downloads(&files.assets()));
        assets = Some((files.assets().join("indexes").join(format!("{}.json", reference.id)), list));
    }
    fetch(client, downloads, concurrency).await?;
    if let Some((path, list)) = assets {
        replace(&path, &list)?;
    }
    replace(path, &bytes)?;
    Ok(())
}

async fn fetch(client: &HttpClient, downloads: Vec<Download>, concurrency: usize) -> Result<(), LaunchError> {
    download_with_progress(client, download::missing(downloads), concurrency, &|_| {}).await
}

/// Writes beside the file and renames, so a launch never reads half of it.
fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let waiting = path.with_extension("json.new");
    std::fs::write(&waiting, bytes)?;
    std::fs::rename(&waiting, path)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, SystemTime};

    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    /// A stand-in for Mojang's servers: what's at each path, and what was asked for.
    #[derive(Clone, Default)]
    struct Mojang {
        pages: Arc<Mutex<HashMap<String, Vec<u8>>>>,
        asked: Arc<Mutex<Vec<String>>>,
        address: String,
    }

    impl Mojang {
        async fn open() -> Self {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mojang = Self { address: format!("http://{}", listener.local_addr().unwrap()), ..Self::default() };
            let serving = mojang.clone();
            tokio::spawn(async move {
                while let Ok((mut socket, _)) = listener.accept().await {
                    let serving = serving.clone();
                    tokio::spawn(async move {
                        let mut request = vec![0; 4096];
                        let read = socket.read(&mut request).await.unwrap_or(0);
                        let path = String::from_utf8_lossy(&request[..read]).split(' ').nth(1).unwrap_or("").to_string();
                        serving.asked.lock().unwrap().push(path.clone());
                        let page = serving.pages.lock().unwrap().get(&path).cloned();
                        let (status, body) = page.map_or(("404 Not Found", Vec::new()), |body| ("200 OK", body));
                        let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                        let _ = socket.write_all(head.as_bytes()).await;
                        let _ = socket.write_all(&body).await;
                    });
                }
            });
            mojang
        }

        fn put(&self, path: &str, body: impl Into<Vec<u8>>) -> (String, String, usize) {
            let body = body.into();
            let (sha1, size) = (hex(Sha1::digest(&body).as_slice()), body.len());
            self.pages.lock().unwrap().insert(path.into(), body);
            (format!("{}{path}", self.address), sha1, size)
        }

        fn version(&self, library: &str) -> Vec<u8> {
            let (url, sha1, size) = self.put(&format!("/{library}.jar"), library);
            let (jar, jar_sha1, jar_size) = self.put("/client.jar", "the game");
            json!({
                "id": "26.1", "mainClass": "Main",
                "downloads": { "client": { "url": jar, "sha1": jar_sha1, "size": jar_size } },
                "libraries": [{ "name": format!("org.lwjgl:lwjgl-freetype:{library}"), "downloads": { "artifact": { "path": format!("{library}.jar"), "url": url, "sha1": sha1, "size": size } } }],
            }).to_string().into_bytes()
        }

        /// Offers this file as 26.1.
        fn offer(&self, version: &[u8]) {
            let (url, sha1, _) = self.put("/26.1.json", version);
            self.put("/versions.json", json!({ "versions": [{ "id": "26.1", "url": url, "sha1": sha1 }] }).to_string());
        }

        fn offer_java(&self, name: &str) {
            let (url, sha1, size) = self.put("/java", format!("java {name}"));
            let binary = java::java_binary(Path::new("")).to_string_lossy().replace('\\', "/");
            let (manifest, ..) = self.put("/java.json", json!({ "files": { binary: { "type": "file", "executable": true, "downloads": { "raw": { "sha1": sha1, "size": size, "url": url } } } } }).to_string());
            self.put("/runtimes.json", json!({ "here": { "java-runtime-epsilon": [{ "manifest": { "url": manifest }, "version": { "name": name } }] } }).to_string());
        }

        async fn look(&self, files: &GameFiles) -> Refreshed {
            let (versions, java) = (format!("{}/versions.json", self.address), format!("{}/runtimes.json", self.address));
            refresh_from(&Sources { versions: &versions, java: &java }, &crate::http_client().unwrap(), files, 4, &|| true).await
        }
    }

    fn folder(name: &str) -> GameFiles {
        let root = std::env::temp_dir().join(format!("wisp-refresh-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        GameFiles::new(root)
    }

    fn saved(files: &GameFiles, bytes: &[u8]) -> PathBuf {
        let path = files.versions().join("26.1/26.1.json");
        replace(&path, bytes).unwrap();
        path
    }

    fn install_java(files: &GameFiles, version: &str) -> PathBuf {
        let home = files.runtimes().join("java-runtime-epsilon/here");
        let java = java::java_binary(&home);
        replace(&java, b"old java").unwrap();
        std::fs::write(home.join(".wisp-installed"), version).unwrap();
        // Put in a while ago, as a real one would be.
        let marker = std::fs::File::options().write(true).open(home.join(".wisp-installed")).unwrap();
        marker.set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap();
        java
    }

    fn java_now(files: &GameFiles) -> PathBuf {
        java::installed(&files.runtimes(), "java-runtime-epsilon", "here").unwrap()
    }

    #[tokio::test]
    async fn a_fixed_version_is_used_once_all_of_it_is_here() {
        let (mojang, files) = (Mojang::open().await, folder("fixed"));
        let path = saved(&files, &mojang.version("3.4.1"));
        let fixed = mojang.version("3.4.1-mojang");
        mojang.offer(&fixed);
        assert_eq!(mojang.look(&files).await.versions, ["26.1"]);
        assert_eq!(std::fs::read(&path).unwrap(), fixed);
        assert!(files.libraries().join("3.4.1-mojang.jar").is_file());
        // The next look finds nothing to do, and fetches nothing but the list.
        mojang.asked.lock().unwrap().clear();
        assert!(mojang.look(&files).await.is_empty());
        assert_eq!(*mojang.asked.lock().unwrap(), ["/versions.json"]);
    }

    #[tokio::test]
    async fn a_fix_that_cant_be_fetched_leaves_the_version_playable() {
        let (mojang, files) = (Mojang::open().await, folder("cut-off"));
        let old = mojang.version("3.4.1");
        let path = saved(&files, &old);
        mojang.offer(&mojang.version("3.4.1-mojang"));
        // One library never arrives, or arrives damaged.
        mojang.pages.lock().unwrap().remove("/3.4.1-mojang.jar");
        assert!(mojang.look(&files).await.is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), old);
        mojang.put("/3.4.1-mojang.jar", "something else");
        assert!(mojang.look(&files).await.is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), old);
    }

    #[tokio::test]
    async fn no_internet_changes_nothing() {
        let files = folder("offline");
        let path = saved(&files, b"{}");
        let java = install_java(&files, "25.0.1");
        let nobody = Mojang { address: "http://127.0.0.1:9".into(), ..Mojang::default() };
        assert!(nobody.look(&files).await.is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), b"{}");
        assert_eq!(java_now(&files), java);
    }

    #[tokio::test]
    async fn newer_java_goes_beside_the_one_in_use() {
        let (mojang, files) = (Mojang::open().await, folder("java"));
        let old = install_java(&files, "25.0.1");
        mojang.offer_java("25.0.5.1-1");
        // Cut off halfway: the old one stays the one to use.
        let binary = mojang.pages.lock().unwrap().remove("/java").unwrap();
        assert!(mojang.look(&files).await.is_empty());
        assert_eq!(java_now(&files), old);

        mojang.put("/java", binary);
        assert_eq!(mojang.look(&files).await.java, ["25.0.5"]);
        assert_eq!(std::fs::read(java_now(&files)).unwrap(), b"java 25.0.5.1-1");
        assert!(old.is_file(), "a game may still be running on it");
        assert!(mojang.look(&files).await.is_empty());

        // Settings shows one Java, and deleting it deletes both builds.
        let listed = java::installed_runtimes(&files.runtimes());
        assert_eq!(listed.iter().map(|java| (java.platform.as_str(), java.version.as_str())).collect::<Vec<_>>(), [("here", "25.0.5.1-1")]);
        java::remove_runtime(&files.runtimes(), "java-runtime-epsilon", "here").unwrap();
        assert!(!old.exists() && java::installed(&files.runtimes(), "java-runtime-epsilon", "here").is_none());
    }

    #[tokio::test]
    async fn a_replaced_java_goes_after_a_week() {
        let (mojang, files) = (Mojang::open().await, folder("week"));
        let old = install_java(&files, "25.0.1");
        mojang.offer_java("25.0.5.1-1");
        mojang.look(&files).await;
        java::clear_replaced(&files.runtimes());
        assert!(old.is_file());
        let marker = files.runtimes().join("java-runtime-epsilon/here+25.0.5.1-1/.wisp-installed");
        std::fs::File::options().write(true).open(marker).unwrap().set_modified(SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60)).unwrap();
        // Older still, as it would be by then.
        let first = files.runtimes().join("java-runtime-epsilon/here/.wisp-installed");
        std::fs::File::options().write(true).open(first).unwrap().set_modified(SystemTime::now() - Duration::from_secs(40 * 24 * 60 * 60)).unwrap();
        java::clear_replaced(&files.runtimes());
        assert!(!old.exists() && java_now(&files).is_file());
    }

    #[tokio::test]
    async fn stops_when_a_game_starts() {
        let (mojang, files) = (Mojang::open().await, folder("game"));
        saved(&files, &mojang.version("3.4.1"));
        mojang.offer(&mojang.version("3.4.1-mojang"));
        let list = format!("{}/versions.json", mojang.address);
        let sources = Sources { versions: &list, java: &list };
        assert!(refresh_from(&sources, &crate::http_client().unwrap(), &files, 4, &|| false).await.is_empty());
        assert_eq!(*mojang.asked.lock().unwrap(), ["/versions.json"]);
    }
}
