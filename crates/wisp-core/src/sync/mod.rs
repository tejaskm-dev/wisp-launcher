//! Cloud sync: worlds, instances, options and server lists follow you from computer to computer
//! through storage you already have: a folder a cloud app keeps in step (iCloud Drive, OneDrive,
//! Google Drive, Dropbox, Syncthing...) or any folder you share. Wisp runs no server and signs in
//! to nothing.
//!
//! - `folders` finds the cloud folders on this computer.
//! - `remote` is the sync folder: objects, commits and one file per computer, never edited.
//! - `plan` decides what a world should do from its history and this computer's copy.
//! - `worlds` and `instances` move one world or instance each way; instances merge, worlds never.
//! - `run` goes through every world and instance and does what's needed, one at a time.
//! - `engine` is what the app calls: before a game starts, after it closes, every so often in
//!   between, and for whatever the sync page asks.

mod engine;
mod folders;
mod instances;
mod merge;
mod plan;
mod remote;
#[cfg(test)]
mod failures;
mod run;
mod state;
mod worlds;

use std::collections::HashMap;
use std::path::Path;

pub use engine::{
    Activity, Checked, Choice, Context, DeviceSeen, Direction, ItemState, ItemStatus, LaunchCheck, Overview, Phase, Resolution, Scope, Step, SyncPlan, Trouble, TroubleAction, TroubleKind, Unfinished, Version, before_launch, check_folder, check_in, connect, disconnect,
    fetch_item, finish_before_playing, finish_cut_off, finish_cut_off_servers, overview, plan_ahead, resolve, restore_version, run, take_out, versions, world_states,
};
pub use folders::{CloudFolder, FolderKind, detect, kind_of, wisp_folder_in};
pub use remote::{FOLDER_NAME, ItemKind, RemoteSummary};
pub use state::{Event, EventKind, FolderChoice};
pub use worlds::world_key;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Snapshot(crate::snapshots::SnapshotError),
    #[error("{0}")]
    Remote(#[from] remote::RemoteError),
    /// A file changed while it was being sent; the next sync sends the new one.
    #[error("a file changed while it was being sent")]
    Changing,
    /// Asked to stop (a game is starting): what's done stays done, the rest waits.
    #[error("stopped")]
    Stopped,
    #[error("There isn't enough room on this computer.")]
    NoRoom { needed: u64, free: u64 },
    /// The sync folder's drive or account is full.
    #[error("The sync folder is full.")]
    FolderFull,
    #[error("Wisp isn't allowed to write in the sync folder.")]
    NotAllowed,
    /// Something about this world or instance keeps it from syncing, in words for the player.
    #[error("{0}")]
    Odd(String),
    #[error("{0}")]
    Other(String),
}

impl SyncError {
    /// An error from writing in the sync folder.
    pub(crate) fn folder(error: std::io::Error) -> Self {
        if crate::disk::is_full(&error) {
            Self::FolderFull
        } else if matches!(error.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) {
            Self::NotAllowed
        } else {
            Self::Io(error)
        }
    }
}

impl From<crate::snapshots::SnapshotError> for SyncError {
    fn from(error: crate::snapshots::SnapshotError) -> Self {
        use crate::snapshots::SnapshotError;
        match error {
            SnapshotError::Changing => Self::Changing,
            SnapshotError::Stopped => Self::Stopped,
            SnapshotError::Io(error) => Self::Io(error),
            other => Self::Snapshot(other),
        }
    }
}

/// Why a download didn't happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchError {
    /// The server says the file isn't there any more (or sent something else): it was taken down.
    Gone,
    /// It couldn't be asked: no internet, or the server didn't answer.
    Unreachable,
}

/// What sync needs from the internet: mods are downloaded from Modrinth rather than copied
/// through the sync folder. Implemented by the app (and by tests, without any internet).
pub trait Fetch {
    /// Downloads `url` into `target`, checking the file's SHA-1.
    fn download(&self, url: &str, sha1: &str, target: &Path) -> Result<(), FetchError>;
    /// Which of these files Modrinth has, by SHA-1, with where to download each. None when
    /// Modrinth can't be asked right now.
    fn known(&self, sha1s: &[String]) -> Option<HashMap<String, String>>;
}

/// This computer's sync id (made up the first time it's asked for).
pub fn this_device(data: &Path) -> String {
    state::Store::new(data).load().map(|state| state.device_id).unwrap_or_default()
}

/// The SHA-1 of a file, read a little at a time.
pub fn sha1_of_file(path: &std::path::Path) -> std::io::Result<String> {
    crate::snapshots::hash_file(path)
}

/// A SHA-1 as lowercase hex, for checking downloads.
pub fn sha1_of(bytes: &[u8]) -> String {
    remote::sha1_hex(bytes)
}

/// No internet: everything goes through the sync folder.
pub struct Offline;

impl Fetch for Offline {
    fn download(&self, _url: &str, _sha1: &str, _target: &Path) -> Result<(), FetchError> {
        Err(FetchError::Unreachable)
    }

    fn known(&self, _sha1s: &[String]) -> Option<HashMap<String, String>> {
        None
    }
}
