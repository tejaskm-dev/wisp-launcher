//! What the app calls: turning sync on and off, syncing everything or one instance, checking
//! before a game starts, looking back through versions, and the overview the sync page and the
//! badges show. The work itself is in `run`.
//!
//! It adapts to what it finds rather than following a fixed script:
//! - before a game starts, only that instance and its worlds are synced, newest copy first;
//! - after it closes, what it changed goes up straight away;
//! - worlds being played on another computer are left alone until it's done with them;
//! - copies that turn out identical are just recorded, never sent again;
//! - files a cloud app hasn't finished bringing are waited for, not half-read;
//! - big downloads (a new world or instance over a gigabyte) wait to be asked for.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::folders::{FolderKind, kind_of};
use super::instances::{self, InstanceManifest};
use super::plan::Line;
use super::remote::{Commit, DeviceRecord, ItemKind, Playing, Remote, RemoteError};
use super::run::{DAY, LocalWorld, Next, Run, instance_key, size};
use super::state::{Event, EventKind, FolderChoice, State, Store, write_json};
use super::worlds::{self, Brought, Keep, Who, World, WorldManifest, content_hash};
use super::{Fetch, SyncError};
use crate::device::DeviceInfo;
use crate::instances::{GAME_DIR, Instance, InstanceStore};
use crate::settings::SyncPrefs;
use crate::snapshots::Snapshots;
use crate::swap;

const STATUS: &str = "status.json";
/// What a folder that isn't a cloud app's is called in sentences.
const ANY_FOLDER: &str = "the sync folder";
/// How long to wait for another Wisp on this computer to finish syncing.
const TURN: Duration = Duration::from_secs(30);

/// What sync uses on this computer.
pub struct Context<'a> {
    /// Wisp's data folder.
    pub data: &'a Path,
    pub instances: &'a InstanceStore,
    pub snapshots: &'a Snapshots,
    pub prefs: &'a SyncPrefs,
    pub device: &'a DeviceInfo,
    pub fetch: &'a dyn Fetch,
    /// Told what's moving as it moves (None when nothing is).
    pub activity: &'a dyn Fn(Option<Activity>),
    /// Whether an instance is being played (or starting) here, asked again before each step.
    pub playing: &'a dyn Fn(&str) -> bool,
    /// Runs the last step of changing an instance while it can't be started. False when it's
    /// being played: then the step didn't run.
    pub hold: &'a dyn Fn(&str, &mut dyn FnMut()) -> bool,
    /// Whether to stop as soon as it's safe, because a game wants to start.
    pub stop: &'a dyn Fn() -> bool,
    /// How many of a world's automatic restore points to keep.
    pub keep_restore_points: usize,
    pub now: fn() -> i64,
}

/// What to sync this time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope<'a> {
    Everything,
    /// One instance (by its id here) and its worlds: before it starts and after it closes.
    Instance(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// Sync isn't set up on this computer.
    #[default]
    Off,
    Idle,
    Working,
    /// A cloud app is still bringing files; sync tries again shortly.
    Waiting,
    /// The folder isn't there (a drive unplugged, a cloud app signed out).
    Unreachable,
    /// A newer Wisp uses the folder in a way this one doesn't know.
    NeedsUpdate,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    Checking,
    Sending,
    Bringing,
    /// Everything has arrived and is being put in place.
    Placing,
}

/// Something moving right now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub key: String,
    pub name: String,
    pub direction: Direction,
    pub done: u64,
    pub total: u64,
    pub step: Step,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSeen {
    pub id: String,
    pub name: String,
    pub os: String,
    pub seen: i64,
    /// Names of the instances it's playing right now.
    pub playing: Vec<String>,
    pub this: bool,
}

/// One version to choose from when a world changed in two places.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub commit: String,
    pub device: String,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum ItemState {
    /// The same here and in the cloud, as of `at` (made by `device`).
    Synced { at: i64, device: String },
    /// Waiting to go up, and why.
    Pending { why: Option<String> },
    /// Newer in the cloud; comes down when it can (always before it's played).
    CloudNewer { at: i64, device: String },
    /// Changed here and on another computer. Worlds are never merged: pick one, or keep both.
    Conflict { choices: Vec<Choice>, here_at: Option<i64> },
    /// Being played on another computer right now.
    InUse { device: String },
    /// A cloud app is still bringing some of its files. Stuck once that takes over an hour: the
    /// other computers have been asked to send them again.
    Waiting {
        files: u32,
        #[serde(default)]
        since: Option<i64>,
        #[serde(default)]
        stuck: bool,
    },
    /// In the cloud but not on this computer.
    CloudOnly { at: i64, device: String, bytes: u64, needs_instance: bool },
    /// Taken out of the cloud (by `device`); this computer's copy stays.
    Removed { device: String },
    /// Synced by a newer Wisp than this one.
    NeedsUpdate {},
    Failed { message: String, advice: Option<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemStatus {
    pub key: String,
    pub kind: ItemKind,
    pub name: String,
    /// The instance on this computer (its id here), when there is one.
    pub instance_id: Option<String>,
    #[serde(default)]
    pub instance_name: Option<String>,
    /// For a world, its folder.
    pub world: Option<String>,
    pub state: ItemState,
    /// How big its newest version is.
    #[serde(default)]
    pub bytes: Option<u64>,
    /// How many versions of it the cloud has.
    #[serde(default)]
    pub versions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TroubleKind {
    Unreachable,
    NeedsUpdate,
    DiskFull,
    FolderFull,
    NotAllowed,
    Clock,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TroubleAction {
    Retry,
    OpenFolder,
    CheckUpdates,
    PickFolder,
}

/// The one thing wrong with sync as a whole, and what to do about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trouble {
    pub kind: TroubleKind,
    pub title: String,
    pub advice: String,
    pub action: Option<TroubleAction>,
}

impl Trouble {
    /// `about` is the sync folder's name ("iCloud Drive"), or for clocks the other computer's.
    pub(super) fn new(kind: TroubleKind, about: &str) -> Self {
        let (title, advice, action) = match kind {
            TroubleKind::Unreachable if about == ANY_FOLDER => ("Can't find the sync folder".into(), "Is the drive it's on connected? Everything here is safe, and syncs again once it's back.".into(), Some(TroubleAction::Retry)),
            TroubleKind::Unreachable => (format!("Can't reach {about}"), format!("Is {about} running and signed in? Everything here is safe, and syncs again once it's back."), Some(TroubleAction::Retry)),
            TroubleKind::NeedsUpdate => ("Update Wisp to keep syncing".into(), "Another computer has a newer Wisp, which keeps this folder in a way this one doesn't know. Nothing is synced here until it's updated too.".into(), Some(TroubleAction::CheckUpdates)),
            TroubleKind::DiskFull => ("This computer's disk is full".into(), "Make some room and Wisp carries on where it left off. Nothing was changed.".into(), Some(TroubleAction::Retry)),
            TroubleKind::FolderFull => (format!("{about} is full"), "Make some room there and Wisp carries on. Everything on this computer is safe, but not everything is in the cloud yet.".into(), Some(TroubleAction::Retry)),
            TroubleKind::NotAllowed => (format!("Wisp isn't allowed to write in {about}"), "Give Wisp access to the folder in your system's settings, or pick another folder.".into(), Some(TroubleAction::OpenFolder)),
            TroubleKind::Clock => (format!("This computer's clock and {about}'s don't agree"), "Check the date and time on both. Until they match, a world changed in two places is kept twice, since Wisp can't tell which was played last.".into(), None),
            TroubleKind::Other => ("Sync didn't finish".into(), about.to_string(), Some(TroubleAction::Retry)),
        };
        let title: String = title.chars().take(1).flat_map(char::to_uppercase).chain(title.chars().skip(1)).collect();
        Self { kind, title, advice, action }
    }
}

/// Everything the sync page and badges show.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub phase: Phase,
    pub folder: Option<FolderChoice>,
    /// Plain words about the phase, when there's something to say.
    pub message: Option<String>,
    pub last_synced: Option<i64>,
    pub devices: Vec<DeviceSeen>,
    pub items: Vec<ItemStatus>,
    /// How much space the sync folder takes.
    pub usage: Option<u64>,
    /// What sync settled by itself this time, a sentence each (worlds changed on two computers).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settled: Vec<String>,
    #[serde(default)]
    pub trouble: Option<Trouble>,
    /// What sync did lately, newest first.
    #[serde(default)]
    pub log: Vec<Event>,
}

/// An update that was cut off and can't be finished yet.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unfinished {
    pub instance_id: String,
    pub name: String,
    pub why: String,
}

/// What stands in the way of starting an instance.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchCheck {
    /// Worlds changed here and elsewhere; the player chooses before playing them.
    pub conflicts: Vec<ItemStatus>,
    /// Another computer is playing this instance right now.
    pub in_use: Option<String>,
    /// Some files are still arriving: the cloud's newest copy isn't all here yet.
    pub waiting: u32,
    /// An update that was cut off and couldn't be finished: playing now would play half of it.
    pub unfinished: Vec<ItemStatus>,
    /// Newest copies that couldn't be brought here.
    pub failed: Vec<ItemStatus>,
}

/// How to settle a world that changed in two places.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "keep", rename_all = "kebab-case")]
pub enum Resolution {
    /// This computer's copy becomes the newest everywhere.
    Here,
    /// The copy from `commit` replaces this one (kept as a restore point).
    Cloud { commit: String },
    /// This copy becomes a world of its own beside the cloud's.
    Both { commit: String },
}

/// What turning sync on with a folder would do.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPlan {
    pub label: String,
    pub kind: FolderKind,
    pub worlds: u32,
    pub instances: u32,
    /// What would go up at most, before compression.
    pub send_bytes: u64,
    pub cloud_worlds: u32,
    pub cloud_instances: u32,
    pub bring_bytes: u64,
    pub free_here: Option<u64>,
    /// Why turning it on wouldn't work, if it wouldn't.
    pub problem: Option<String>,
}

/// One version of a world or instance in the cloud.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub commit: String,
    pub at: i64,
    pub device: String,
    pub this_device: bool,
    pub files: u32,
    pub bytes: u64,
    /// It's what's on this computer now.
    pub current: bool,
    pub newest: bool,
    /// How many of its files aren't in the folder (yet).
    pub missing: u32,
}

/// What reading every file in the sync folder found.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub files: u32,
    pub bytes: u64,
    pub damaged: u32,
    /// Files a version needs that aren't there.
    pub missing: u32,
    pub repaired: u32,
}

fn save_overview(store: &Store, overview: &Overview) {
    // Losing it costs nothing: the next sync works it out again.
    let _ = write_json(&store.dir().join(STATUS), overview);
}

/// Where things stood after the last sync (cheap: nothing is checked).
pub fn overview(data: &Path) -> Overview {
    let store = Store::new(data);
    let Ok(state) = store.load() else { return Overview::default() };
    if state.folder.is_none() {
        return Overview::default();
    }
    let mut overview: Overview = std::fs::read(store.dir().join(STATUS)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    overview.folder = state.folder.clone();
    overview.last_synced = state.last_synced;
    overview.log = store.log();
    if overview.phase == Phase::Off {
        overview.phase = Phase::Idle;
    }
    overview
}

/// The sync folder in a sentence: "iCloud Drive", or "the sync folder" for one of the player's own.
pub(super) fn called(folder: &FolderChoice) -> &str {
    if folder.kind == FolderKind::Folder { ANY_FOLDER } else { &folder.label }
}

fn turn(store: &Store) -> Result<super::state::Turn, SyncError> {
    store.turn(TURN)?.ok_or_else(|| SyncError::Other("Another Wisp on this computer is syncing right now.".into()))
}

fn described(path: &Path) -> (FolderKind, String) {
    let parent = path.parent().unwrap_or(path);
    if path.file_name().is_some_and(|name| name == super::FOLDER_NAME) { kind_of(parent) } else { kind_of(path) }
}

/// Turns sync on with `path` (a Wisp folder, new or one another computer made), then syncs.
pub fn connect(ctx: &Context, path: &Path) -> Result<Overview, SyncError> {
    let store = Store::new(ctx.data);
    let turn = turn(&store)?;
    let mut state = store.load()?;
    let (kind, label) = described(path);
    let remote = Remote::new(path, &state.device_id);
    if remote.needs_newer_wisp()? {
        return Err(SyncError::Other("A newer Wisp uses this folder. Update Wisp on this computer first.".into()));
    }
    remote.set_up((ctx.now)()).map_err(SyncError::folder)?;
    // A different folder than before starts afresh: what was synced there means nothing here.
    // The same one goes on where it left off, even if there's nothing in it: its cloud app may only
    // be about to fill it, and what really is gone is put back like at any other sync.
    let before = state.folder.as_ref().map(|folder| folder.path.clone()).or_else(|| state.last_folder.clone());
    let same = before.is_some_and(|before| before == path || crate::disk::same_file(&before, path));
    let known: Vec<String> = state.items.keys().cloned().collect();
    for key in known {
        if !same {
            state.items.remove(&key);
            state.gone.remove(&key);
            store.forget_item(&key);
        }
    }
    if !same {
        state.declined.clear();
        state.places.clear();
        state.gone.clear();
        state.sending.clear();
        store.set_unused(&Default::default())?;
    }
    state.waits.clear();
    state.sightings.clear();
    state.folder = Some(FolderChoice { path: path.to_path_buf(), kind, label, since: (ctx.now)() });
    state.last_folder = Some(path.to_path_buf());
    // Not the first thing a computer that hardly knows the folder should do.
    state.last_tidy = (ctx.now)();
    store.save(&state)?;
    run_in_turn(ctx, &store, Scope::Everything, HashSet::new(), &turn)
}

/// Turns sync off here. Nothing is deleted: the sync folder and every world stay as they are.
pub fn disconnect(ctx: &Context) -> Result<Overview, SyncError> {
    let store = Store::new(ctx.data);
    let _turn = turn(&store)?;
    let mut state = store.load()?;
    if let Some(folder) = &state.folder {
        // Tell the other computers this one has stopped playing anything.
        let remote = Remote::new(&folder.path, &state.device_id);
        if remote.reachable() && !remote.needs_newer_wisp().unwrap_or(true) {
            let record = record(ctx, &remote, &state, Vec::new());
            let _ = remote.write_device(&DeviceRecord { wants: Vec::new(), ..record });
        }
        state.last_folder = Some(folder.path.clone());
    }
    state.folder = None;
    store.save(&state)?;
    let overview = Overview::default();
    save_overview(&store, &overview);
    Ok(overview)
}

/// Writes this computer's record: that it's around, and which instances it's playing.
pub fn check_in(ctx: &Context) -> Result<(), SyncError> {
    let store = Store::new(ctx.data);
    let state = store.load()?;
    let Some(folder) = &state.folder else { return Ok(()) };
    let remote = Remote::new(&folder.path, &state.device_id);
    if !remote.reachable() || remote.needs_newer_wisp()? {
        return Ok(());
    }
    write_record(ctx, &remote, &state, None)
}

fn record(ctx: &Context, remote: &Remote, state: &State, playing: Vec<Playing>) -> DeviceRecord {
    DeviceRecord {
        id: state.device_id.clone(),
        name: ctx.device.name.clone(),
        os: ctx.device.os.clone(),
        seen: (ctx.now)(),
        playing,
        wants: state.wanted.iter().cloned().collect(),
        items: remote.items().map_or(0, |items| items.len() as u32),
    }
}

/// `finishing` is an instance whose game just closed: it counts as played until what it changed
/// has been sent, so no other computer starts from the version before.
fn write_record(ctx: &Context, remote: &Remote, state: &State, finishing: Option<&str>) -> Result<(), SyncError> {
    let now = (ctx.now)();
    let previous: HashMap<String, i64> = remote
        .devices()
        .into_iter()
        .find(|record| record.id == state.device_id)
        .map(|record| record.playing.into_iter().map(|play| (play.item, play.since)).collect())
        .unwrap_or_default();
    let playing = ctx
        .instances
        .list()
        .into_iter()
        .filter_map(|instance| {
            let key = instance_key(instance.sync_id.as_deref()?);
            let since = previous.get(&key).copied();
            let playing = (ctx.playing)(&instance.id) || (finishing == Some(instance.id.as_str()) && since.is_some());
            playing.then(|| Playing { item: key, name: instance.name, since: since.unwrap_or(now) })
        })
        .collect();
    remote.write_device(&record(ctx, remote, state, playing)).map_err(SyncError::folder)
}

/// Finishes updates to instances and worlds that were cut off (a crash, a power cut), whether or
/// not sync is on. Instances being played are left alone. Returns the ones that can't be finished
/// yet: something has their files open, usually.
pub fn finish_cut_off(data: &Path, instances: &InstanceStore, playing: &dyn Fn(&str) -> bool, now: i64) -> Vec<Unfinished> {
    let mut stuck = Vec::new();
    let mut events = Vec::new();
    for instance in instances.list() {
        let Some(dir) = instances.dir_of(&instance.id) else { continue };
        let saves = dir.join(GAME_DIR).join(crate::worlds::SAVES);
        for base in [dir.as_path(), saves.as_path()] {
            if !swap::unfinished(base) || playing(&instance.id) {
                continue;
            }
            let called = |label: &str| if label.is_empty() { instance.name.clone() } else { label.to_string() };
            match swap::recover(base) {
                Ok(done) => events.extend(done.iter().map(|label| Event { at: now, kind: EventKind::Finished, text: format!("Finished an update to {} that had been cut off.", called(label)), key: None })),
                Err(errors) => stuck.extend(errors.into_iter().map(|(label, error)| Unfinished { instance_id: instance.id.clone(), name: called(&label), why: error.to_string() })),
            }
        }
    }
    Store::new(data).note(events);
    stuck
}

/// Finishes an update to one instance that was cut off, before it starts: played half updated, what
/// was played would be written over when the update is finished later. Says why if it can't be.
pub fn finish_before_playing(data: &Path, instances: &InstanceStore, instance_id: &str, now: i64) -> Result<(), String> {
    match finish_cut_off(data, instances, &|id| id != instance_id, now).into_iter().find(|unfinished| unfinished.instance_id == instance_id) {
        Some(unfinished) => Err(format!("An update to {} was cut off, and can't be finished yet: {}. Close anything that may have its files open, then try again.", unfinished.name, unfinished.why)),
        None => Ok(()),
    }
}

/// The same for the servers Wisp hosts: going back to a backup of one may have been cut off.
pub fn finish_cut_off_servers(servers: &Path) {
    for server in std::fs::read_dir(servers).into_iter().flatten().flatten() {
        if swap::unfinished(&server.path()) {
            let _ = swap::recover(&server.path());
        }
    }
}

/// Syncs everything (or one instance and its worlds).
pub fn run(ctx: &Context, scope: Scope) -> Result<Overview, SyncError> {
    let store = Store::new(ctx.data);
    let turn = turn(&store)?;
    run_in_turn(ctx, &store, scope, HashSet::new(), &turn)
}

fn stopped(store: &Store, mut previous: Overview, phase: Phase, trouble: Trouble) -> Overview {
    previous.phase = phase;
    previous.message = Some(trouble.advice.clone());
    previous.trouble = Some(trouble);
    previous.settled = Vec::new();
    save_overview(store, &previous);
    previous
}

/// What went wrong with the folder as a whole, going by an error.
pub(super) fn trouble_of(error: &SyncError, remote: &Remote, folder: Option<&FolderChoice>) -> Trouble {
    let kind = match error {
        SyncError::FolderFull => TroubleKind::FolderFull,
        SyncError::NotAllowed => TroubleKind::NotAllowed,
        SyncError::Io(error) if crate::disk::is_full(error) => TroubleKind::DiskFull,
        _ if !remote.reachable() => TroubleKind::Unreachable,
        _ => TroubleKind::Other,
    };
    match folder {
        Some(folder) if kind != TroubleKind::Other => Trouble::new(kind, called(folder)),
        _ => Trouble::new(kind, &error.to_string()),
    }
}

/// The instances on this computer. An instance's folder copied by hand still says it's the
/// original, and can't be played or changed as one of its own: it's left out.
pub(super) fn instances_here(instances: &InstanceStore) -> Vec<Instance> {
    let mut seen = HashSet::new();
    instances.list().into_iter().filter(|instance| seen.insert(instance.id.clone())).filter_map(|instance| instances.get(&instance.id)).collect()
}

fn run_in_turn(ctx: &Context, store: &Store, scope: Scope, asked: HashSet<String>, turn: &super::state::Turn) -> Result<Overview, SyncError> {
    Ok(run_through(ctx, store, scope, asked, turn)?.0)
}

/// Syncs, and says whether it got to the end (with whatever went wrong with single items).
fn run_through(ctx: &Context, store: &Store, scope: Scope, asked: HashSet<String>, _turn: &super::state::Turn) -> Result<(Overview, bool), SyncError> {
    let state = store.load()?;
    let Some(folder) = state.folder.clone() else {
        return Ok((Overview::default(), true));
    };
    let now = (ctx.now)();
    let stuck = finish_cut_off(ctx.data, ctx.instances, ctx.playing, now);
    let remote = Remote::new(&folder.path, &state.device_id);
    let previous = overview(ctx.data);
    if !remote.reachable() {
        return Ok((stopped(store, previous, Phase::Unreachable, Trouble::new(TroubleKind::Unreachable, called(&folder))), false));
    }
    if remote.needs_newer_wisp()? {
        return Ok((stopped(store, previous, Phase::NeedsUpdate, Trouble::new(TroubleKind::NeedsUpdate, called(&folder))), false));
    }
    let mut run = Run::new(ctx, store, state, remote, asked);
    let finishing = match scope {
        Scope::Instance(id) => Some(id),
        Scope::Everything => None,
    };
    let done = go_through(&mut run, scope, finishing, &stuck);
    (ctx.activity)(None);
    match done {
        Ok(()) | Err(SyncError::Stopped) => {}
        Err(error) => {
            // What was done is kept, and so is what was learned.
            let _ = run.save();
            store.note(std::mem::take(&mut run.events));
            let trouble = trouble_of(&error, &run.remote, Some(&folder));
            let phase = if trouble.kind == TroubleKind::Unreachable { Phase::Unreachable } else { Phase::Failed };
            return Ok((stopped(store, previous, phase, trouble), false));
        }
    }
    let interrupted = matches!(done, Err(SyncError::Stopped));

    let Run { mut state, remote, waiting, wanted, settled, events, trouble, mut statuses, .. } = run;
    // Ask the other computers for whatever couldn't be had this time (a full run starts the list
    // afresh; anything less only adds to it).
    if scope == Scope::Everything && !interrupted {
        state.wanted = wanted;
        if now - state.last_check >= DAY || state.last_check > now {
            state.last_check = now;
        }
    } else {
        state.wanted.extend(wanted);
    }
    if waiting == 0 && !interrupted && trouble.as_ref().is_none_or(|trouble| trouble.kind == TroubleKind::Clock) {
        state.last_synced = Some(now);
    }
    // Measuring the folder means walking all of it, so it's done at most hourly.
    let usage = if previous.usage.is_some() && (scope != Scope::Everything || (0..60 * 60 * 1000).contains(&(now - state.last_usage))) {
        previous.usage
    } else {
        state.last_usage = now;
        Some(remote.usage())
    };
    store.save(&state)?;
    // (Not being able to say so doesn't undo the sync.)
    let _ = write_record(ctx, &remote, &state, None);
    store.note(events);

    // Items outside this run keep what they last said.
    if scope != Scope::Everything || interrupted {
        let done: HashSet<String> = statuses.iter().map(|status| status.key.clone()).collect();
        statuses.extend(previous.items.into_iter().filter(|status| !done.contains(&status.key)));
    }
    let names: HashMap<String, String> = instances_here(ctx.instances).into_iter().filter_map(|instance| Some((instance_key(instance.sync_id.as_deref()?), instance.name))).collect();
    let mut devices: Vec<DeviceSeen> = remote
        .devices()
        .into_iter()
        .map(|record| {
            let this = record.id == state.device_id;
            let noticed = state.sightings.get(&record.id).map_or(record.seen, |sighting| sighting.noticed);
            let fresh = now - noticed < 3 * 60 * 1000;
            DeviceSeen {
                this,
                playing: if this || fresh { record.playing.iter().map(|play| names.get(&play.item).cloned().unwrap_or_else(|| play.name.clone())).collect() } else { Vec::new() },
                // A clock that's ahead doesn't make it seen in the future.
                seen: record.seen.min(now.max(noticed)),
                id: record.id,
                name: record.name,
                os: record.os,
            }
        })
        .collect();
    devices.sort_by_key(|device| (!device.this, std::cmp::Reverse(device.seen)));
    let message = (waiting > 0).then(|| {
        let files = if waiting == 1 { "1 file".to_string() } else { format!("{waiting} files") };
        format!("Waiting for {} to bring {files} from your other computer.", called(&folder))
    });
    let phase = match &trouble {
        Some(trouble) if trouble.kind != TroubleKind::Clock => Phase::Failed,
        _ if waiting > 0 => Phase::Waiting,
        _ => Phase::Idle,
    };
    let overview = Overview { phase, folder: state.folder.clone(), message, last_synced: state.last_synced, devices, items: statuses, usage, settled, trouble, log: store.log() };
    save_overview(store, &overview);
    Ok((overview, true))
}

fn go_through(run: &mut Run, scope: Scope, finishing: Option<&str>, stuck: &[Unfinished]) -> Result<(), SyncError> {
    let ctx = run.ctx;
    run.remote.set_up(run.now).map_err(SyncError::folder)?;
    run.look_around();
    // (A full folder can still be brought from.)
    if let Err(error) = write_record(ctx, &run.remote, &run.state, finishing) {
        run.cannot_write(error)?;
    }
    run.finish_sending()?;
    run.serve()?;
    run.link_instances()?;
    run.save()?;

    // One that's half updated is neither its old self nor its new one: it isn't touched.
    let whole = |instance: &Instance| !stuck.iter().any(|unfinished| unfinished.instance_id == instance.id);
    let in_scope = |instance: &Instance| whole(instance) && match scope {
        Scope::Everything => true,
        Scope::Instance(id) => instance.id == id,
    };
    // Instances first: a world needs its instance.
    let locals = instances_here(ctx.instances);
    let prefs = ctx.prefs;
    if prefs.instances || prefs.options || prefs.servers || prefs.resource_packs || prefs.screenshots {
        let mut keys: BTreeSet<String> = locals.iter().filter(|instance| in_scope(instance)).filter_map(|instance| instance.sync_id.as_deref().map(instance_key)).collect();
        if scope == Scope::Everything {
            let kept_out: HashSet<String> = locals.iter().filter(|instance| !whole(instance)).filter_map(|instance| instance.sync_id.as_deref().map(instance_key)).collect();
            keys.extend(run.remote.items()?.into_iter().filter(|key| key.starts_with("i-") && !kept_out.contains(key)));
        }
        for key in &keys {
            let local = locals.iter().find(|instance| instance.sync_id.as_deref().map(instance_key).as_ref() == Some(key));
            run.instance(key, local)?;
        }
    }
    // Then worlds, in every instance here (including ones that just arrived).
    if prefs.worlds {
        let locals = instances_here(ctx.instances);
        for instance in locals.iter().filter(|instance| in_scope(instance)) {
            run.worlds(instance)?;
        }
        // Worlds whose instance isn't on this computer can't be placed; say so.
        if scope == Scope::Everything {
            let here: HashSet<&str> = locals.iter().filter_map(|instance| instance.sync_id.as_deref()).collect();
            for key in run.remote.items()?.into_iter().filter(|key| key.starts_with("w-")) {
                let Ok(history) = run.remote.history(&key) else { continue };
                let line = Line { commits: history.commits, ..Line::default() };
                let Some(head) = line.live().first().map(|commit| (*commit).clone()) else { continue };
                if here.contains(head.instance.as_str()) {
                    continue;
                }
                run.statuses.push(ItemStatus {
                    key,
                    kind: ItemKind::World,
                    name: head.name,
                    instance_id: None,
                    instance_name: None,
                    world: head.world,
                    state: ItemState::CloudOnly { at: head.at, device: head.device_name, bytes: head.bytes, needs_instance: true },
                    bytes: Some(head.bytes),
                    versions: line.commits.iter().filter(|commit| !commit.removed).count() as u32,
                });
            }
        }
    }
    // (Tidying can wait for a day when everything can be read.)
    if scope == Scope::Everything
        && let Err(error) = run.tidy()
        && (matches!(error, SyncError::Stopped) || !run.remote.reachable())
    {
        return Err(error);
    }
    Ok(())
}

/// Syncs an instance and its worlds just before it starts, and says what stands in the way.
pub fn before_launch(ctx: &Context, instance_id: &str) -> Result<LaunchCheck, SyncError> {
    let instance = ctx.instances.get(instance_id);
    let name = instance.as_ref().map(|instance| instance.name.clone()).unwrap_or_default();
    let mut check = LaunchCheck::default();
    for unfinished in finish_cut_off(ctx.data, ctx.instances, ctx.playing, (ctx.now)()).into_iter().filter(|unfinished| unfinished.instance_id == instance_id) {
        check.unfinished.push(ItemStatus {
            key: instance_id.to_string(),
            kind: ItemKind::Instance,
            name: unfinished.name,
            instance_id: Some(instance_id.to_string()),
            instance_name: Some(name.clone()),
            world: None,
            state: ItemState::Failed { message: format!("An update to it was cut off, and can't be finished yet: {}.", unfinished.why), advice: Some("Close anything that may have its files open, then try again.".into()) },
            bytes: None,
            versions: 0,
        });
    }
    if !check.unfinished.is_empty() || Store::new(ctx.data).load()?.folder.is_none() {
        return Ok(check);
    }
    let store = Store::new(ctx.data);
    let (overview, finished) = {
        let turn = turn(&store)?;
        run_through(ctx, &store, Scope::Instance(instance_id), HashSet::new(), &turn)?
    };
    if matches!(overview.phase, Phase::Unreachable | Phase::NeedsUpdate) {
        return Ok(check);
    }
    if !finished {
        // Whether this is the newest can't be told, and that has to be said.
        let trouble = overview.trouble.unwrap_or_else(|| Trouble::new(TroubleKind::Other, "it stopped partway"));
        check.failed.push(ItemStatus {
            key: instance_id.to_string(),
            kind: ItemKind::Instance,
            name: name.clone(),
            instance_id: Some(instance_id.to_string()),
            instance_name: Some(name),
            world: None,
            state: ItemState::Failed { message: trouble.title, advice: Some(trouble.advice) },
            bytes: None,
            versions: 0,
        });
        return Ok(check);
    }
    let own = ctx.instances.get(instance_id).and_then(|instance| instance.sync_id).map(|id| instance_key(&id));
    check.in_use = own.and_then(|own| {
        let store = Store::new(ctx.data);
        let state = store.load().ok()?;
        let remote = Remote::new(&state.folder.as_ref()?.path, &state.device_id);
        let mut run = Run::new(ctx, &store, state, remote, HashSet::new());
        run.look_around();
        run.elsewhere.remove(&own)
    });
    for item in overview.items.into_iter().filter(|item| item.instance_id.as_deref() == Some(instance_id)) {
        match &item.state {
            ItemState::Conflict { .. } => check.conflicts.push(item),
            ItemState::InUse { device } => check.in_use = Some(device.clone()),
            ItemState::Waiting { files, .. } => check.waiting += files,
            ItemState::Failed { .. } => check.failed.push(item),
            _ => {}
        }
    }
    Ok(check)
}

/// Brings a world or instance that's only in the cloud here, big or not, even if it was removed
/// here before. One that's here and was taken out of the cloud is synced again.
pub fn fetch_item(ctx: &Context, key: &str) -> Result<Overview, SyncError> {
    let store = Store::new(ctx.data);
    let turn = turn(&store)?;
    let mut state = store.load()?;
    state.declined.remove(key);
    store.save(&state)?;
    run_in_turn(ctx, &store, Scope::Everything, HashSet::from([key.to_string()]), &turn)
}

/// The sync folder, if it can be used right now.
fn open(state: &State) -> Result<Remote, SyncError> {
    let folder = state.folder.as_ref().ok_or_else(|| SyncError::Other("Sync is off.".into()))?;
    let remote = Remote::new(&folder.path, &state.device_id);
    if !remote.reachable() {
        return Err(SyncError::Other(Trouble::new(TroubleKind::Unreachable, called(folder)).title));
    }
    if remote.needs_newer_wisp()? {
        return Err(SyncError::Other("A newer Wisp uses the sync folder. Update Wisp on this computer first.".into()));
    }
    Ok(remote)
}

/// Takes a world out of the cloud. Every computer keeps the copy it has; they just stop syncing it.
pub fn take_out(ctx: &Context, key: &str) -> Result<Overview, SyncError> {
    let store = Store::new(ctx.data);
    let _turn = turn(&store)?;
    let mut state = store.load()?;
    let remote = open(&state)?;
    let line = Line { commits: remote.history(key)?.commits, ..Line::default() };
    let tips = line.live();
    if let Some(like) = tips.first() {
        let who = Who { device: &state.device_id, device_name: &ctx.device.name, now: (ctx.now)().max(like.at + 1) };
        remote.write_commit(&worlds::removal(&tips, like, &who)).map_err(SyncError::folder)?;
        let text = format!("Took {} out of the cloud. Every computer keeps the copy it has.", like.name);
        store.note(vec![Event { at: (ctx.now)(), kind: EventKind::Removed, text, key: Some(key.to_string()) }]);
    }
    // (What it was stays known: another world of that name later isn't this one.)
    state.declined.insert(key.to_string());
    store.save(&state)?;
    let mut overview = overview(ctx.data);
    if let Some(item) = overview.items.iter_mut().find(|item| item.key == key) {
        item.state = ItemState::Removed { device: ctx.device.name.clone() };
    }
    save_overview(&store, &overview);
    Ok(overview)
}

/// The instance a world (by its key) belongs to on this computer, and the world, if it's here.
fn find_world(run: &mut Run, key: &str) -> Result<(Instance, Option<LocalWorld>), SyncError> {
    for instance in instances_here(run.ctx.instances) {
        let Some(sync_id) = instance.sync_id.clone() else { continue };
        if !key.starts_with(&format!("w-{sync_id}-")) {
            continue;
        }
        if (run.ctx.playing)(&instance.id) {
            return Err(SyncError::Other(format!("{} is being played. Close the game first.", instance.name)));
        }
        let world = run.worlds_here(&instance, &sync_id)?.into_iter().find(|world| world.key == key);
        return Ok((instance, world));
    }
    Err(SyncError::Other("That world's instance isn't on this computer.".into()))
}

fn still_arriving() -> SyncError {
    SyncError::Other("Some of that version's files are still on their way. Nothing was changed; try again in a moment.".into())
}

/// Settles a world that changed here and on another computer.
pub fn resolve(ctx: &Context, key: &str, resolution: Resolution) -> Result<Overview, SyncError> {
    let store = Store::new(ctx.data);
    let turn = turn(&store)?;
    let state = store.load()?;
    let remote = open(&state)?;
    let mut run = Run::new(ctx, &store, state, remote, HashSet::new());
    let (instance, local) = find_world(&mut run, key)?;
    let sync_id = instance.sync_id.clone().unwrap_or_default();
    let history = run.remote.history(key)?;
    let line = run.line(history);
    let tips: Vec<Commit> = line.live().into_iter().cloned().collect();
    let local = local.ok_or_else(|| SyncError::Other("That world isn't on this computer any more.".into()))?;
    let game_dir = ctx.instances.game_dir(&instance.id).ok_or_else(|| SyncError::Other("that instance is gone".into()))?;
    let world = World { key, instance_id: &instance.id, instance_sync: &sync_id, folder: &local.folder, cloud_name: &local.cloud_name, dir: &local.dir, name: &local.name };
    let ids: Vec<String> = tips.iter().map(|tip| tip.id.clone()).collect();
    let chosen = match &resolution {
        Resolution::Here => {
            run.upload(&world, &line, ids.clone(), ids)?;
            None
        }
        Resolution::Cloud { commit } | Resolution::Both { commit } => Some(tips.iter().find(|tip| tip.id == *commit).cloned().ok_or_else(|| SyncError::Other("That version isn't the newest any more. Look again.".into()))?),
    };
    if let Some(commit) = chosen {
        if matches!(resolution, Resolution::Both { .. }) {
            // All of the other version first, so that nothing is copied for nothing.
            if worlds::fetch(&run.remote, ctx.snapshots, &local.dir, &commit, None, &|_, _| Ok(()))?.is_err() {
                return Err(still_arriving());
            }
            // This computer's copy becomes its own world, named after this computer.
            let own = run.fresh_name(&game_dir.join(crate::worlds::SAVES), instance.sync_id.as_deref().unwrap_or_default(), &format!("{} ({})", local.name, ctx.device.name))?;
            crate::worlds::import_folder(&local.dir, &game_dir, &own)?;
        }
        match run.bring(&world, &commit, Keep::ForGood)? {
            Next::Done(ItemState::Synced { .. }) => {}
            Next::Done(ItemState::Waiting { .. }) => return Err(still_arriving()),
            _ => return Err(SyncError::Other("The game started meanwhile. Nothing was changed.".into())),
        }
        if tips.len() > 1 {
            run.tie_to(&line, &tips, &commit, &world)?;
        }
    }
    (ctx.activity)(None);
    run.save()?;
    store.note(std::mem::take(&mut run.events));
    drop(run);
    run_in_turn(ctx, &store, Scope::Instance(&instance.id), HashSet::new(), &turn)
}

/// The versions of a world or instance in the cloud, newest first.
pub fn versions(ctx: &Context, key: &str) -> Result<Vec<Version>, SyncError> {
    let store = Store::new(ctx.data);
    let state = store.load()?;
    let remote = open(&state)?;
    let device = state.device_id.clone();
    let mut run = Run::new(ctx, &store, state, remote, HashSet::new());
    run.only_looking = true;
    // What's here now, for a world: it may have been played since the last sync.
    let content = match find_world(&mut run, key) {
        Ok((instance, Some(world))) => ctx.snapshots.scan(&world.dir, &instance.id, &world.folder).ok().map(|scan| content_hash(&scan.files)),
        Ok((_, None)) => None,
        Err(_) => run.state.items.get(key).map(|synced| synced.content.clone()),
    };
    let line = Line { commits: run.remote.history(key)?.commits, ..Line::default() };
    let newest = line.live().first().map(|commit| commit.id.clone());
    let base = run.state.items.get(key).map(|synced| synced.base.clone());
    // One of several with the same contents is the current one: the one last synced, if it is.
    let now = line.commits.iter().filter(|commit| !commit.removed && Some(&commit.content) == content.as_ref()).max_by_key(|commit| (Some(&commit.id) == base.as_ref(), commit.at)).map(|commit| commit.id.clone());
    let mut there: HashMap<String, bool> = HashMap::new();
    let mut missing = |commit: &Commit| -> u32 {
        let needed = match needed_by(&run.remote, commit) {
            Ok(needed) => needed,
            Err(_) => return 1,
        };
        needed.into_iter().filter(|hash| !*there.entry(hash.clone()).or_insert_with(|| run.remote.has(hash))).count() as u32
    };
    Ok(line
        .commits
        .iter()
        .rev()
        .filter(|commit| !commit.removed)
        .map(|commit| Version {
            commit: commit.id.clone(),
            at: commit.at,
            device: commit.device_name.clone(),
            this_device: commit.device == device,
            files: commit.files,
            bytes: commit.bytes,
            current: now.as_ref() == Some(&commit.id),
            newest: newest.as_ref() == Some(&commit.id),
            missing: missing(commit),
        })
        .collect())
}

/// The contents a version needs from the folder.
fn needed_by(remote: &Remote, commit: &Commit) -> Result<BTreeSet<String>, RemoteError> {
    Ok(match commit.kind {
        ItemKind::World => remote.get_json::<WorldManifest>(&commit.manifest)?.files.into_iter().map(|file| file.hash).collect(),
        ItemKind::Instance => instances::stored_hashes(&remote.get_json(&commit.manifest)?).into_iter().collect(),
    })
}

/// Goes back to an earlier version, or (for a world, with `as_copy`) brings it back as a world of
/// its own.
pub fn restore_version(ctx: &Context, key: &str, commit: &str, as_copy: bool) -> Result<Overview, SyncError> {
    let store = Store::new(ctx.data);
    let turn = turn(&store)?;
    let state = store.load()?;
    let remote = open(&state)?;
    let mut run = Run::new(ctx, &store, state, remote, HashSet::new());
    let history = run.remote.history(key)?;
    let line = run.line(history);
    let version = line.get(commit).filter(|commit| !commit.removed).cloned().ok_or_else(|| SyncError::Other("That version isn't in the cloud any more.".into()))?;
    let live: Vec<Commit> = line.live().into_iter().cloned().collect();
    let parents: Vec<String> = if live.is_empty() { line.heads().0.iter().map(|commit| commit.id.clone()).collect() } else { live.iter().map(|commit| commit.id.clone()).collect() };
    let instance = if key.starts_with("i-") {
        let instance = instances_here(ctx.instances).into_iter().find(|instance| instance.sync_id.as_deref().map(instance_key).as_deref() == Some(key)).ok_or_else(|| SyncError::Other("That instance isn't on this computer.".into()))?;
        if (ctx.playing)(&instance.id) {
            return Err(SyncError::Other(format!("{} is being played. Close the game first.", instance.name)));
        }
        let target: InstanceManifest = run.remote.get_json(&version.manifest).map_err(|_| still_arriving())?;
        let theirs = run.merged(&line, &parents, true, 0).ok();
        match run.instance_merge(key, &instance, &line, &live, parents, theirs, Some(&target))? {
            Next::Done(ItemState::Synced { .. }) => {}
            Next::Done(ItemState::Waiting { .. }) => return Err(still_arriving()),
            Next::Done(ItemState::Pending { why }) => return Err(SyncError::Other(format!("{}. Try again in a moment.", why.unwrap_or_else(|| "It can't be done right now".into())))),
            _ => return Err(SyncError::Changing),
        }
        instance
    } else {
        let (instance, local) = find_world(&mut run, key)?;
        let sync_id = instance.sync_id.clone().unwrap_or_default();
        let saves = ctx.instances.game_dir(&instance.id).ok_or_else(|| SyncError::Other("that instance is gone".into()))?.join(crate::worlds::SAVES);
        std::fs::create_dir_all(&saves)?;
        let put = |run: &mut Run, world: &World| match run.bring_only(world, &version, Keep::ForGood)? {
            Brought::Done(_) => Ok(()),
            Brought::Waiting(_) => Err(still_arriving()),
            Brought::Playing => Err(SyncError::Other("The game started meanwhile. Nothing was changed.".into())),
        };
        match local.filter(|_| !as_copy) {
            Some(local) => {
                let world = World { key, instance_id: &instance.id, instance_sync: &sync_id, folder: &local.folder, cloud_name: &local.cloud_name, dir: &local.dir, name: &local.name };
                put(&mut run, &world)?;
                run.upload(&world, &line, parents, Vec::new())?;
            }
            None => {
                let folder = run.fresh_name(&saves, &sync_id, version.world.as_deref().unwrap_or(&version.name))?;
                let dir = saves.join(&folder);
                // (It's a new world from here on, with a key of its own.)
                let own = worlds::world_key(&sync_id, &folder);
                put(&mut run, &World { key: &own, instance_id: &instance.id, instance_sync: &sync_id, folder: &folder, cloud_name: &folder, dir: &dir, name: &version.name })?;
            }
        }
        instance
    };
    let text = if as_copy { format!("Brought back an earlier {} as a world of its own.", version.name) } else { format!("Put {} back to an earlier version, everywhere.", version.name) };
    run.events.push(Event { at: run.now, kind: EventKind::Restored, text, key: Some(key.to_string()) });
    (ctx.activity)(None);
    run.save()?;
    store.note(std::mem::take(&mut run.events));
    drop(run);
    run_in_turn(ctx, &store, Scope::Instance(&instance.id), HashSet::new(), &turn)
}

/// Reads every file in the sync folder and checks it. Damaged and missing ones are written again
/// if this computer has them, and asked of the others if not.
pub fn check_folder(ctx: &Context) -> Result<Checked, SyncError> {
    let store = Store::new(ctx.data);
    let _turn = turn(&store)?;
    let mut state = store.load()?;
    let remote = open(&state)?;
    let mut checked = Checked::default();
    let mut wrong: BTreeSet<String> = BTreeSet::new();
    let objects = remote.objects()?;
    let total: u64 = objects.iter().map(|(_, bytes)| *bytes).sum();
    let mut there: HashSet<String> = HashSet::new();
    for (hash, bytes) in objects {
        if (ctx.stop)() {
            (ctx.activity)(None);
            return Err(SyncError::Stopped);
        }
        (ctx.activity)(Some(Activity { key: String::new(), name: "the sync folder".into(), direction: Direction::Down, done: checked.bytes, total, step: Step::Checking }));
        checked.files += 1;
        checked.bytes += bytes;
        match remote.check_object(&hash) {
            Ok(true) => {}
            // (One that's only in the cloud, and that's away, isn't damaged.)
            Err(RemoteError::Missing) => {}
            Ok(false) | Err(_) => {
                checked.damaged += 1;
                wrong.insert(hash.clone());
            }
        }
        there.insert(hash);
    }
    (ctx.activity)(None);
    for key in remote.items()? {
        for commit in remote.history(&key)?.commits.iter().filter(|commit| !commit.removed) {
            let needed = needed_by(&remote, commit).unwrap_or_default();
            for hash in needed.into_iter().chain([commit.manifest.clone()]) {
                if !there.contains(&hash) && !remote.has(&hash) && wrong.insert(hash) {
                    checked.missing += 1;
                }
            }
        }
    }
    let mut here: HashMap<String, std::path::PathBuf> = HashMap::new();
    if !wrong.is_empty() {
        let mut cache = store.hash_cache();
        for instance in instances_here(ctx.instances) {
            let Some(dir) = ctx.instances.dir_of(&instance.id) else { continue };
            if let Ok(looked) = instances::look(&instance, &dir, ctx.prefs, &mut cache, &mut state.known_files, &super::Offline) {
                here.extend(looked.sources(&dir.join(GAME_DIR)).into_iter().map(|(hash, path)| (hash.to_string(), path)));
            }
        }
    }
    let manifests: HashMap<String, String> = state.items.iter().filter_map(|(key, synced)| Some((synced.commit.as_ref()?.manifest.clone(), key.clone()))).collect();
    for hash in wrong {
        let done = if let Some(bytes) = manifests.get(&hash).and_then(|key| store.sent(key)) {
            remote.replace_bytes(&hash, &bytes)
        } else if ctx.snapshots.has_object(&hash) {
            remote.put_compressed(&hash, &ctx.snapshots.object_file(&hash))
        } else if let Some(path) = here.get(&hash) {
            remote.put_file(&hash, path)
        } else {
            Ok(false)
        };
        if done.map_err(SyncError::folder)? {
            checked.repaired += 1;
        } else {
            state.wanted.insert(hash);
        }
    }
    remote.settle().map_err(SyncError::folder)?;
    store.save(&state)?;
    let _ = write_record(ctx, &remote, &state, None);
    if checked.repaired > 0 {
        let text = format!("Checked the sync folder and put right {} of its files.", checked.repaired);
        store.note(vec![Event { at: (ctx.now)(), kind: EventKind::Repaired, text, key: None }]);
    }
    Ok(checked)
}

/// What turning sync on with `path` would do. Nothing is written.
pub fn plan_ahead(ctx: &Context, path: &Path) -> Result<SyncPlan, SyncError> {
    let store = Store::new(ctx.data);
    let state = store.load()?;
    let (kind, label) = described(path);
    let mut plan = SyncPlan { label, kind, worlds: 0, instances: 0, send_bytes: 0, cloud_worlds: 0, cloud_instances: 0, bring_bytes: 0, free_here: crate::device::free_space(ctx.data), problem: None };
    for instance in instances_here(ctx.instances) {
        plan.instances += u32::from(ctx.prefs.instances);
        let Some(game_dir) = ctx.instances.game_dir(&instance.id) else { continue };
        if ctx.prefs.worlds {
            for world in crate::worlds::list(&game_dir) {
                plan.worlds += 1;
                plan.send_bytes += crate::storage::dir_size(&game_dir.join(crate::worlds::SAVES).join(&world.folder));
            }
        }
        // (Mods Modrinth has aren't sent, so configs are most of the rest.)
        if ctx.prefs.instances {
            plan.send_bytes += crate::storage::dir_size(&game_dir.join("config"));
        }
    }
    let remote = Remote::new(path, &state.device_id);
    if remote.needs_newer_wisp()? {
        plan.problem = Some("A newer Wisp uses this folder. Update Wisp on this computer first.".into());
        return Ok(plan);
    }
    if remote.is_set_up() {
        for key in remote.items().unwrap_or_default() {
            let line = Line { commits: remote.history(&key).map(|history| history.commits).unwrap_or_default(), ..Line::default() };
            let Some(head) = line.live().first().map(|commit| (*commit).clone()) else { continue };
            if head.kind == ItemKind::World { plan.cloud_worlds += 1 } else { plan.cloud_instances += 1 };
            if head.device != state.device_id {
                plan.bring_bytes += head.bytes;
            }
        }
    }
    // The nearest folder that's there: is it one Wisp can write in, with room in it?
    let nearest = path.ancestors().find(|folder| folder.exists());
    plan.problem = match nearest {
        None => Some("That folder isn't there.".into()),
        Some(folder) if !folder.is_dir() => Some("There's a file where the folder should be.".into()),
        Some(folder) if std::fs::metadata(folder).is_ok_and(|meta| meta.permissions().readonly()) => Some(format!("Wisp isn't allowed to write in {}.", folder.display())),
        Some(folder) if folder.starts_with(ctx.data) => Some("That's inside Wisp's own folder. Pick one your cloud app looks after.".into()),
        Some(_) => plan.free_here.filter(|free| plan.bring_bytes > *free).map(|free| format!("What's in the cloud needs {}, and this computer has {} free.", size(plan.bring_bytes), size(free))),
    };
    Ok(plan)
}

/// The world sync state for a world's badge, by instance id and folder.
pub fn world_states(overview: &Overview) -> HashMap<(String, String), ItemState> {
    overview
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::World)
        .filter_map(|item| Some(((item.instance_id.clone()?, item.world.clone()?), item.state.clone())))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicI64, Ordering};

    use super::*;
    use crate::instances::{Loader, NewInstance};
    use crate::sync::FetchError;
    use crate::servers::{ListedServer, listed, set_listed};

    static CLOCK: AtomicI64 = AtomicI64::new(1_700_000_000_000);

    fn tick() -> i64 {
        CLOCK.fetch_add(1000, Ordering::SeqCst)
    }

    /// Modrinth has none of the test files, and there's no internet to download from.
    struct NoMods;
    impl Fetch for NoMods {
        fn download(&self, _url: &str, _sha1: &str, _target: &Path) -> Result<(), FetchError> {
            Err(FetchError::Unreachable)
        }
        fn known(&self, _sha1s: &[String]) -> Option<HashMap<String, String>> {
            Some(HashMap::new())
        }
    }

    /// One computer: its own data folder, instances and restore points.
    struct Computer {
        data: PathBuf,
        instances: InstanceStore,
        snapshots: Snapshots,
        prefs: SyncPrefs,
        device: DeviceInfo,
        playing: Cell<bool>,
    }

    impl Computer {
        fn new(root: &Path, name: &str) -> Self {
            let data = root.join(name);
            std::fs::create_dir_all(&data).unwrap();
            Self {
                instances: InstanceStore::new(data.join("instances")),
                snapshots: Snapshots::new(data.join("journal")),
                data,
                // These computers ask about conflicts unless a test turns settling on.
                prefs: SyncPrefs { settle_conflicts: false, ..SyncPrefs::default() },
                device: DeviceInfo { name: name.into(), os: "macOS".into() },
                playing: Cell::new(false),
            }
        }

        fn with<T>(&self, act: impl FnOnce(&Context) -> T) -> T {
            self.with_mods(&NoMods, act)
        }

        fn with_mods<T>(&self, fetch: &dyn Fetch, act: impl FnOnce(&Context) -> T) -> T {
            let playing = |_: &str| self.playing.get();
            let hold = |_: &str, work: &mut dyn FnMut()| {
                if !self.playing.get() {
                    work();
                }
                !self.playing.get()
            };
            act(&Context {
                data: &self.data,
                instances: &self.instances,
                snapshots: &self.snapshots,
                prefs: &self.prefs,
                device: &self.device,
                fetch,
                activity: &|_| {},
                playing: &playing,
                hold: &hold,
                stop: &|| false,
                keep_restore_points: 10,
                now: tick,
            })
        }

        fn sync(&self) -> Overview {
            self.with(|ctx| run(ctx, Scope::Everything).unwrap())
        }

        fn only(&self) -> Instance {
            let list = self.instances.list();
            assert_eq!(list.len(), 1, "one instance expected");
            list.into_iter().next().unwrap()
        }

        fn game(&self) -> PathBuf {
            self.instances.game_dir(&self.only().id).unwrap()
        }

        fn world(&self, folder: &str) -> PathBuf {
            self.game().join("saves").join(folder)
        }
    }

    fn state_of<'a>(overview: &'a Overview, name: &str) -> &'a ItemState {
        &overview.items.iter().find(|item| item.name == name).unwrap_or_else(|| panic!("no item {name} in {:#?}", overview.items)).state
    }

    fn synced(state: &ItemState) -> bool {
        matches!(state, ItemState::Synced { .. })
    }

    #[test]
    fn a_world_changed_on_two_computers_settles_by_itself() {
        let root = std::env::temp_dir().join(format!("wisp-sync-settle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cloud = root.join("OneDrive/Wisp");
        let mut laptop = Computer::new(&root, "Laptop");
        laptop.prefs.settle_conflicts = true;
        let desktop = Computer::new(&root, "Desktop");
        laptop
            .instances
            .create(NewInstance { name: "Survival".into(), game_version: "1.21.1".into(), loader: Loader::Vanilla, loader_version: None, icon: None }, None, tick())
            .unwrap();
        let world = laptop.world("Home");
        std::fs::create_dir_all(world.join("region")).unwrap();
        std::fs::write(world.join("level.dat"), b"level").unwrap();
        std::fs::write(world.join("region/r.0.0.mca"), vec![1u8; 9000]).unwrap();
        laptop.with(|ctx| connect(ctx, &cloud).unwrap());
        desktop.with(|ctx| connect(ctx, &cloud).unwrap());
        let restore_points = |computer: &Computer| computer.snapshots.for_world(&computer.only().id, "Home").len();

        // Played on both without syncing in between; the desktop's game was the later one. (The
        // laptop's files get older times: written in the same millisecond as the desktop's, at the
        // same size, they'd look unchanged to the scan's cache, which real computers never hit.)
        let long_ago = |path: &Path| std::fs::File::options().write(true).open(path).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000)).unwrap();
        std::fs::write(world.join("region/r.0.0.mca"), vec![4u8; 9000]).unwrap();
        long_ago(&world.join("region/r.0.0.mca"));
        long_ago(&world.join("level.dat"));
        std::fs::write(desktop.world("Home").join("region/r.0.0.mca"), vec![5u8; 9000]).unwrap();
        desktop.sync();
        let before = restore_points(&laptop);
        let settled = laptop.sync();
        assert!(synced(state_of(&settled, "Home")), "{settled:#?}");
        assert_eq!(std::fs::read(world.join("region/r.0.0.mca")).unwrap(), vec![5u8; 9000], "the copy played later wins");
        assert_eq!(settled.settled.len(), 1, "{:?}", settled.settled);
        assert!(settled.settled[0].contains("Kept Desktop's copy"), "{:?}", settled.settled);
        // This computer's copy wasn't thrown away: it's a restore point.
        assert!(restore_points(&laptop) > before);
        assert!(laptop.snapshots.for_world(&laptop.only().id, "Home").iter().any(|point| point.reason == crate::snapshots::SnapshotReason::BeforeRestore));
        // It stays settled: the next sync has nothing to say.
        assert!(laptop.sync().settled.is_empty());

        // The other way round: this computer played last, so its copy goes up and reaches the desktop.
        std::fs::write(desktop.world("Home").join("region/r.0.0.mca"), vec![6u8; 9000]).unwrap();
        desktop.sync();
        std::fs::write(world.join("region/r.0.0.mca"), vec![7u8; 9000]).unwrap();
        std::fs::write(world.join("level.dat"), b"level, saved just now").unwrap();
        let mine = laptop.sync();
        assert!(synced(state_of(&mine, "Home")), "{mine:#?}");
        assert!(mine.settled.iter().any(|line| line.contains("Kept this computer's copy")), "{:?}", mine.settled);
        let desk = desktop.sync();
        assert!(synced(state_of(&desk, "Home")), "{desk:#?}");
        assert_eq!(std::fs::read(desktop.world("Home").join("region/r.0.0.mca")).unwrap(), vec![7u8; 9000]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn two_computers_share_worlds_instances_options_and_servers() {
        let root = std::env::temp_dir().join(format!("wisp-sync-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cloud = root.join("iCloud Drive/Wisp");
        let laptop = Computer::new(&root, "Laptop");
        let desktop = Computer::new(&root, "Desktop");

        // The laptop has a Fabric instance with a world, options, a server, a config and a jar.
        laptop
            .instances
            .create(NewInstance { name: "Survival".into(), game_version: "1.21.1".into(), loader: Loader::Fabric, loader_version: Some("0.16.5".into()), icon: None }, Some("0.16.5".into()), tick())
            .unwrap();
        let game = laptop.game();
        let world = laptop.world("Cherry Hills");
        std::fs::create_dir_all(world.join("region")).unwrap();
        std::fs::write(world.join("level.dat"), b"not really nbt").unwrap();
        std::fs::write(world.join("region/r.0.0.mca"), vec![1u8; 40_000]).unwrap();
        std::fs::write(game.join("options.txt"), "version:3955\nfov:0.5\nguiScale:3\nkey_key.jump:key.keyboard.space\n").unwrap();
        set_listed(&game, &[ListedServer { name: "Hub".into(), ip: "hub.example.net".into(), icon: None, accept_textures: None }]).unwrap();
        std::fs::create_dir_all(game.join("config")).unwrap();
        std::fs::write(game.join("config/minimap.toml"), "zoom = 2").unwrap();
        std::fs::write(game.join("config/sodium-options.json"), "{\"quality\": \"fancy\"}").unwrap();
        std::fs::create_dir_all(game.join("mods")).unwrap();
        std::fs::write(game.join("mods/my-own-mod.jar"), b"PK custom jar").unwrap();

        // Turning sync on sends everything.
        let first = laptop.with(|ctx| connect(ctx, &cloud).unwrap());
        assert!(synced(state_of(&first, "Survival")), "{first:#?}");
        assert!(synced(state_of(&first, "Cherry Hills")), "{first:#?}");
        assert_eq!(first.folder.as_ref().unwrap().path, cloud);

        // The desktop already has its own options with a different GUI scale.
        let other = desktop.with(|ctx| connect(ctx, &cloud).unwrap());
        assert!(synced(state_of(&other, "Survival")), "{other:#?}");
        assert!(synced(state_of(&other, "Cherry Hills")), "{other:#?}");
        let there = desktop.only();
        assert_eq!((there.name.as_str(), there.loader, there.loader_version.as_deref()), ("Survival", Loader::Fabric, Some("0.16.5")));
        assert_eq!(there.sync_id, laptop.only().sync_id);
        let desk_game = desktop.game();
        assert_eq!(std::fs::read(desktop.world("Cherry Hills").join("region/r.0.0.mca")).unwrap().len(), 40_000);
        assert_eq!(std::fs::read_to_string(desk_game.join("config/minimap.toml")).unwrap(), "zoom = 2");
        assert!(!desk_game.join("config/sodium-options.json").exists(), "graphics settings stay on each computer");
        assert_eq!(std::fs::read(desk_game.join("mods/my-own-mod.jar")).unwrap(), b"PK custom jar");
        let options = std::fs::read_to_string(desk_game.join("options.txt")).unwrap();
        assert!(options.contains("fov:0.5") && options.contains("key_key.jump:key.keyboard.space") && !options.contains("guiScale"), "{options}");
        assert_eq!(listed(&desk_game).len(), 1);

        // Nothing changed: syncing again moves nothing and stays in step.
        let again = laptop.sync();
        assert!(synced(state_of(&again, "Cherry Hills")));

        // Played on the desktop: a region changed, a server and a key binding added, GUI scale set there.
        std::fs::write(desktop.world("Cherry Hills").join("region/r.0.0.mca"), vec![2u8; 41_000]).unwrap();
        std::fs::write(desktop.world("Cherry Hills").join("region/r.1.0.mca"), vec![3u8; 500]).unwrap();
        let mut servers = listed(&desk_game);
        servers.push(ListedServer { name: "Friends".into(), ip: "friends.example.net".into(), icon: None, accept_textures: Some(1) });
        set_listed(&desk_game, &servers).unwrap();
        let options = std::fs::read_to_string(desk_game.join("options.txt")).unwrap();
        std::fs::write(desk_game.join("options.txt"), format!("{options}guiScale:2\nkey_key.sneak:key.keyboard.left.shift\n")).unwrap();
        let instance_id = desktop.only().id;
        desktop.with(|ctx| run(ctx, Scope::Instance(&instance_id)).unwrap());

        // The laptop brings it all in, and keeps its own GUI scale.
        let back = laptop.sync();
        assert!(synced(state_of(&back, "Cherry Hills")), "{back:#?}");
        assert_eq!(std::fs::read(world.join("region/r.0.0.mca")).unwrap(), vec![2u8; 41_000]);
        assert!(world.join("region/r.1.0.mca").exists());
        let options = std::fs::read_to_string(game.join("options.txt")).unwrap();
        assert!(options.contains("guiScale:3") && options.contains("key_key.sneak:key.keyboard.left.shift"), "{options}");
        assert_eq!(listed(&game).iter().map(|server| server.name.as_str()).collect::<Vec<_>>(), vec!["Hub", "Friends"]);
        // The version it replaced is a restore point, as is the one that came in.
        assert!(laptop.snapshots.for_world(&laptop.only().id, "Cherry Hills").len() >= 2);

        // Played on both without syncing in between: a conflict, never a merge.
        std::fs::write(world.join("region/r.0.0.mca"), vec![4u8; 41_000]).unwrap();
        std::fs::write(desktop.world("Cherry Hills").join("region/r.0.0.mca"), vec![5u8; 41_000]).unwrap();
        desktop.sync();
        let clash = laptop.sync();
        let ItemState::Conflict { choices, .. } = state_of(&clash, "Cherry Hills").clone() else { panic!("expected a conflict: {clash:#?}") };
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].device, "Desktop");
        let key = clash.items.iter().find(|item| item.name == "Cherry Hills").unwrap().key.clone();

        // Keep both: the laptop's copy becomes its own world; the desktop's takes the old name.
        let settled = laptop.with(|ctx| resolve(ctx, &key, Resolution::Both { commit: choices[0].commit.clone() }).unwrap());
        assert!(synced(state_of(&settled, "Cherry Hills")), "{settled:#?}");
        assert_eq!(std::fs::read(world.join("region/r.0.0.mca")).unwrap(), vec![5u8; 41_000]);
        let copy = laptop.world("Cherry Hills (Laptop)");
        assert_eq!(std::fs::read(copy.join("region/r.0.0.mca")).unwrap(), vec![4u8; 41_000]);
        // The copy goes up as a world of its own, and reaches the desktop.
        laptop.sync();
        let desk = desktop.sync();
        assert!(synced(state_of(&desk, "Cherry Hills (Laptop)")), "{desk:#?}");
        assert!(desktop.world("Cherry Hills (Laptop)").join("level.dat").exists());

        // Both send the same change at the same moment: the branches are tied, not a conflict.
        std::fs::write(world.join("region/r.2.0.mca"), b"same on both").unwrap();
        std::fs::write(desktop.world("Cherry Hills").join("region/r.2.0.mca"), b"same on both").unwrap();
        laptop.with(|ctx| run(ctx, Scope::Instance(&laptop.only().id)).unwrap());
        // (The desktop hadn't seen the laptop's commit yet: it was offline, so to speak.)
        let desk = desktop.sync();
        assert!(synced(state_of(&desk, "Cherry Hills")), "{desk:#?}");
        assert!(synced(state_of(&laptop.sync(), "Cherry Hills")));

        // A change whose files the cloud app hasn't finished bringing: wait, don't half-apply.
        std::fs::write(desktop.world("Cherry Hills").join("region/r.3.0.mca"), vec![9u8; 7000]).unwrap();
        desktop.sync();
        let hash = crate::snapshots::hash_file(&desktop.world("Cherry Hills").join("region/r.3.0.mca")).unwrap();
        let object = cloud.join("objects").join(&hash[..2]).join(&hash[2..]);
        let held = root.join("held-back");
        std::fs::rename(&object, &held).unwrap();
        let waiting = laptop.sync();
        assert!(matches!(state_of(&waiting, "Cherry Hills"), ItemState::Waiting { .. }), "{waiting:#?}");
        assert_eq!(waiting.phase, Phase::Waiting);
        assert!(!world.join("region/r.3.0.mca").exists());
        std::fs::rename(&held, &object).unwrap();
        let arrived = laptop.sync();
        assert!(synced(state_of(&arrived, "Cherry Hills")), "{arrived:#?}");
        assert_eq!(std::fs::read(world.join("region/r.3.0.mca")).unwrap().len(), 7000);

        // While the desktop plays the instance, the laptop leaves its worlds alone.
        let desk_id = desktop.only().id;
        desktop.playing.set(true);
        desktop.with(|ctx| check_in(ctx).unwrap());
        desktop.playing.set(false);
        std::fs::write(desktop.world("Cherry Hills").join("region/r.4.0.mca"), b"mid-session").unwrap();
        desktop.with(|ctx| run(ctx, Scope::Instance(&desk_id)).unwrap());
        desktop.playing.set(true);
        desktop.with(|ctx| check_in(ctx).unwrap());
        desktop.playing.set(false);
        let meanwhile = laptop.sync();
        assert!(matches!(state_of(&meanwhile, "Cherry Hills"), ItemState::InUse { device } if device == "Desktop"), "{meanwhile:#?}");
        let check = laptop.with(|ctx| before_launch(ctx, &laptop.only().id).unwrap());
        assert_eq!(check.in_use.as_deref(), Some("Desktop"));
        desktop.with(|ctx| check_in(ctx).unwrap());
        assert!(synced(state_of(&laptop.sync(), "Cherry Hills")));

        // Taken out of the cloud: both keep their copies and stop syncing it.
        let gone = laptop.with(|ctx| take_out(ctx, &key).unwrap());
        assert!(matches!(state_of(&gone, "Cherry Hills"), ItemState::Removed { .. }));
        let desk = desktop.sync();
        assert!(matches!(state_of(&desk, "Cherry Hills"), ItemState::Removed { .. }), "{desk:#?}");
        assert!(desktop.world("Cherry Hills").join("level.dat").exists());

        // Turning sync off leaves everything where it is.
        laptop.with(|ctx| disconnect(ctx).unwrap());
        assert_eq!(overview(&laptop.data).phase, Phase::Off);
        assert!(cloud.join("wisp-sync.json").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Modrinth "has" every jar (by a made-up link) but serves none of them any more.
    struct TakenDown;
    impl Fetch for TakenDown {
        fn download(&self, _url: &str, _sha1: &str, _target: &Path) -> Result<(), FetchError> {
            Err(FetchError::Gone)
        }
        fn known(&self, sha1s: &[String]) -> Option<HashMap<String, String>> {
            Some(sha1s.iter().map(|hash| (hash.clone(), format!("https://cdn.modrinth.com/data/x/{hash}.jar"))).collect())
        }
    }

    #[test]
    fn a_mod_taken_off_modrinth_comes_through_the_folder() {
        let root = std::env::temp_dir().join(format!("wisp-sync-gone-mod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cloud = root.join("Dropbox/Wisp");
        let laptop = Computer::new(&root, "Laptop");
        let desktop = Computer::new(&root, "Desktop");
        let with = |computer: &Computer, act: &dyn Fn(&Context) -> Overview| computer.with_mods(&TakenDown, act);
        laptop
            .instances
            .create(NewInstance { name: "Modded".into(), game_version: "1.21.1".into(), loader: Loader::Fabric, loader_version: None, icon: None }, None, tick())
            .unwrap();
        std::fs::create_dir_all(laptop.game().join("mods")).unwrap();
        std::fs::write(laptop.game().join("mods/vanished.jar"), b"PK a mod Modrinth dropped").unwrap();

        // Recorded as a Modrinth download, so nothing of it is copied at first.
        with(&laptop, &|ctx| connect(ctx, &cloud).unwrap());
        let objects_before = crate::storage::dir_size(&cloud.join("objects"));
        // The desktop can't download it: it waits, and asks for it.
        let first = with(&desktop, &|ctx| connect(ctx, &cloud).unwrap());
        assert!(matches!(state_of(&first, "Modded"), ItemState::Waiting { .. }), "{first:#?}");
        // It isn't among the instances until all of it is here.
        assert!(desktop.instances.list().is_empty());
        // The laptop sees the request and copies its jar in; then the desktop has it.
        with(&laptop, &|ctx| run(ctx, Scope::Everything).unwrap());
        assert!(crate::storage::dir_size(&cloud.join("objects")) > objects_before);
        let second = with(&desktop, &|ctx| run(ctx, Scope::Everything).unwrap());
        assert!(synced(state_of(&second, "Modded")), "{second:#?}");
        assert_eq!(std::fs::read(desktop.game().join("mods/vanished.jar")).unwrap(), b"PK a mod Modrinth dropped");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_unplugged_folder_is_reported_not_fatal() {
        let root = std::env::temp_dir().join(format!("wisp-sync-gone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let computer = Computer::new(&root, "Laptop");
        let cloud = root.join("USB/Wisp");
        computer.with(|ctx| connect(ctx, &cloud).unwrap());
        std::fs::remove_dir_all(root.join("USB")).unwrap();
        let overview = computer.sync();
        assert_eq!(overview.phase, Phase::Unreachable);
        assert!(overview.message.unwrap().contains("connected"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
