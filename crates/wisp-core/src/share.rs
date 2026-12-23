//! Each file once: the same mod in five instances (and on two servers) takes its room on the disk
//! one time. The copies are hard links, names for one file: every instance keeps its own folder,
//! nothing has to be looked up elsewhere, and what no instance has any more is gone by itself.
//!
//! That only holds while nobody writes into such a file, so Wisp always writes a new one beside it
//! and moves it into place (`disk::copy_over`, downloads, restores).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::HttpClient;
use crate::inventory::sha1_of;
use crate::launch::{Download, DownloadError, Progress, download_all};

/// Folders of an instance whose files nobody writes into: the game, its mods and players swap
/// whole files. (Not `.fabric`, which Fabric rewrites as it likes.)
pub(crate) const INSTANCE_FOLDERS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];

/// The files instances and servers here already have, by size, so another instance that needs one
/// gets it without a download.
#[derive(Debug, Default)]
pub struct Shelf(HashMap<u64, Vec<PathBuf>>);

fn folders_in(dir: PathBuf) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path())
}

impl Shelf {
    pub fn of(data_dir: &Path) -> Self {
        let mut shelf = Self::default();
        let instances = folders_in(data_dir.join("instances")).flat_map(|dir| INSTANCE_FOLDERS.map(|folder| dir.join(crate::instances::GAME_DIR).join(folder)));
        let servers = folders_in(data_dir.join("servers")).map(|dir| dir.join("mods"));
        for folder in instances.chain(servers) {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                if let Ok(meta) = entry.metadata()
                    && meta.is_file()
                {
                    shelf.0.entry(meta.len()).or_default().push(entry.path());
                }
            }
        }
        shelf
    }

    /// Puts what's already on this computer in place, and returns what's left to download. Each
    /// file is read whole and compared with what it should be first: a damaged one never spreads.
    pub fn take(&self, items: Vec<Download>) -> Vec<Download> {
        items.into_iter().filter(|item| !self.put(item)).collect()
    }

    fn put(&self, item: &Download) -> bool {
        let (Some(sha1), Some(size)) = (&item.sha1, item.size) else { return false };
        let Some(source) = self.0.get(&size).into_iter().flatten().find(|path| sha1_of(path).is_some_and(|found| found.eq_ignore_ascii_case(sha1))) else {
            return false;
        };
        item.path.parent().is_none_or(|parent| std::fs::create_dir_all(parent).is_ok()) && put_same(source, &item.path)
    }
}

/// Puts a file somewhere else too: as another name for it, or as a copy on drives without those.
pub fn put_same(source: &Path, target: &Path) -> bool {
    source == target || crate::disk::link_over(source, target).is_ok() || crate::disk::copy_over(source, target).is_ok()
}

/// Downloads files for an instance or a server (whose folder `home` is), taking the ones another
/// one here has from there.
pub async fn fetch(client: &HttpClient, home: &Path, items: Vec<Download>, concurrency: usize, progress: &Arc<Progress>) -> Result<(), DownloadError> {
    let rest = match home.parent().and_then(Path::parent).map(Path::to_path_buf) {
        Some(data_dir) => {
            let all = items.clone();
            tokio::task::spawn_blocking(move || Shelf::of(&data_dir).take(items)).await.unwrap_or(all)
        }
        None => items,
    };
    download_all(client, rest, concurrency, progress).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_what_another_instance_has() {
        let root = std::env::temp_dir().join(format!("wisp-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mods = root.join("instances/one/minecraft/mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("sodium.jar"), b"the mod").unwrap();
        std::fs::write(mods.join("other.jar"), b"another").unwrap();
        let wanted = |name: &str, text: &[u8], sha1: Option<String>| Download {
            url: String::new(),
            path: root.join("instances/two/minecraft/mods").join(name),
            sha1,
            size: Some(text.len() as u64),
            executable: false,
        };
        let sha1 = sha1_of(&mods.join("sodium.jar"));
        let rest = Shelf::of(&root).take(vec![
            wanted("sodium-renamed.jar", b"the mod", sha1.map(|sha1| sha1.to_uppercase())),
            // As long as one that's here, but not it.
            wanted("lookalike.jar", b"the mod", Some("00".repeat(20))),
            wanted("unhashed.jar", b"the mod", None),
        ]);
        assert_eq!(rest.iter().map(|item| item.path.file_name().unwrap().to_str().unwrap()).collect::<Vec<_>>(), ["lookalike.jar", "unhashed.jar"]);
        let taken = root.join("instances/two/minecraft/mods/sodium-renamed.jar");
        assert!(crate::disk::same_file(&taken, &mods.join("sodium.jar")));

        // Replacing one leaves the other as it was.
        std::fs::write(root.join("new.jar"), b"a newer mod").unwrap();
        crate::disk::copy_over(&root.join("new.jar"), &taken).unwrap();
        assert_eq!((std::fs::read(&taken).unwrap(), std::fs::read(mods.join("sodium.jar")).unwrap()), (b"a newer mod".to_vec(), b"the mod".to_vec()));
        std::fs::remove_dir_all(root).unwrap();
    }
}
