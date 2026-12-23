//! One sync: going through the worlds and instances, working out what each needs (`plan`), and
//! doing it.
//!
//! Rules it keeps to, whatever happens:
//! - what's here is kept (as a restore point) before anything takes its place;
//! - something is only changed here when all of what it becomes has arrived, and in one go;
//! - what can't be read, or hasn't arrived, is waited for, never taken for gone;
//! - when it can't be told which of two copies is the right one, both are kept.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::engine::{Activity, Choice, Context, Direction, ItemState, ItemStatus, Step, Trouble, TroubleKind, called};
use super::instances::{self, Changes, Here, InstanceManifest, Placed};
use super::plan::{self, Base, Before, Line, Local, Plan, plan};
use super::remote::{Commit, DeviceRecord, History, ItemKind, Notes, Remote, RemoteError};
use super::state::{Event, EventKind, Place, Sighting, State, Store, Synced, random_id};
use super::worlds::{self, Brought, Keep, Sending, Who, World, WorldManifest, content_hash, own_name, own_start, world_key};
use super::SyncError;
use crate::disk;
use crate::instances::{GAME_DIR, Instance};
use crate::snapshots::FileEntry;
use crate::swap::plain_path;

/// New worlds and instances bigger than this wait to be asked for.
const BIG: u64 = 1024 * 1024 * 1024;
const MINUTE: i64 = 60 * 1000;
const HOUR: i64 = 60 * MINUTE;
pub(super) const DAY: i64 = 24 * HOUR;
/// A computer that checked in this recently while playing is still playing.
const PLAYING_FRESH: i64 = 3 * MINUTE;
/// Clocks this far apart can't tell which of two copies was played last.
const CLOCK_SLACK: i64 = 10 * MINUTE;
/// How long a commit may be missing before it's put back: cloud apps shuffle files about.
const LOST_AFTER: i64 = 10 * MINUTE;

pub(super) fn instance_key(sync_id: &str) -> String {
    format!("i-{sync_id}")
}

/// The real time, for judging the times on files (which come from this computer's clock).
fn real_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// A world on this computer.
#[derive(Debug, Clone)]
pub(super) struct LocalWorld {
    pub folder: String,
    pub dir: PathBuf,
    pub name: String,
    pub key: String,
    /// Its folder name in the cloud (`folder`, usually).
    pub cloud_name: String,
}

/// What a world here holds right now.
struct Seen {
    files: Vec<FileEntry>,
    content: String,
    seed: Option<i64>,
}

/// What came of looking at an item.
pub(super) enum Next {
    Done(ItemState),
    /// Nothing worth showing (it isn't here, and nothing of it is in the cloud).
    Nothing,
    /// Something about it was settled first (branches tied, a world given its own name): look
    /// again from the start.
    Again,
}

pub(super) struct Run<'a, 'c> {
    pub ctx: &'a Context<'c>,
    pub store: &'a Store,
    pub state: State,
    pub remote: Remote,
    pub now: i64,
    /// Items the player asked for, even if big or once declined.
    pub asked: HashSet<String>,
    /// Instances being played on other computers: item key to computer name.
    pub elsewhere: HashMap<String, String>,
    /// Computers whose clock is ahead of this one's: their times can't be compared.
    pub ahead: HashSet<String>,
    /// Another computer has seen more in the folder than has arrived here yet.
    pub arriving: bool,
    pub waiting: u32,
    /// Files other computers can't get; this one copies in any it has.
    pub others_want: HashSet<String>,
    /// Files this computer couldn't get this time.
    pub wanted: BTreeSet<String>,
    /// What was settled without asking, a sentence each.
    pub settled: Vec<String>,
    pub events: Vec<Event>,
    pub trouble: Option<Trouble>,
    pub statuses: Vec<ItemStatus>,
    /// Only looking, without a turn of its own: a sync may be running, so nothing is saved.
    pub only_looking: bool,
}

/// Between an item's key and a number of files: waiting for that many that can't be read. Each
/// number is waited for on its own, so that one that never becomes readable doesn't hold things up
/// for ever, and doesn't make Wisp impatient about the next one that's only late.
const UNREAD: char = ' ';

fn unread_wait(key: &str, unread: u32) -> String {
    format!("{key}{UNREAD}{unread}")
}

impl<'a, 'c> Run<'a, 'c> {
    pub fn new(ctx: &'a Context<'c>, store: &'a Store, state: State, remote: Remote, asked: HashSet<String>) -> Self {
        Self {
            ctx,
            store,
            state,
            remote,
            now: (ctx.now)(),
            asked,
            elsewhere: HashMap::new(),
            ahead: HashSet::new(),
            arriving: false,
            waiting: 0,
            others_want: HashSet::new(),
            wanted: BTreeSet::new(),
            settled: Vec::new(),
            events: Vec::new(),
            trouble: None,
            statuses: Vec::new(),
            only_looking: false,
        }
    }

    fn who<'d>(&self, device: &'d str) -> Who<'d>
    where
        'a: 'd,
    {
        Who { device, device_name: &self.ctx.device.name, now: self.now }
    }

    fn note(&mut self, kind: EventKind, key: &str, text: String) {
        self.events.push(Event { at: self.now, kind, text, key: Some(key.to_string()) });
    }

    pub fn save(&self) -> Result<(), SyncError> {
        if self.only_looking {
            return Ok(());
        }
        Ok(self.store.save(&self.state)?)
    }

    fn going_on(&self) -> Result<(), SyncError> {
        if (self.ctx.stop)() { Err(SyncError::Stopped) } else { Ok(()) }
    }

    fn free(&self) -> Option<u64> {
        crate::device::free_space(self.ctx.data)
    }

    // ── Before anything else ──

    /// Looks at the other computers: who's playing what, who needs what, and whether everything
    /// they know of has arrived here.
    pub fn look_around(&mut self) {
        let mut most = 0;
        let mut sightings = std::mem::take(&mut self.state.sightings);
        let records: Vec<DeviceRecord> = self.remote.devices().into_iter().filter(|record| record.id != self.state.device_id).collect();
        sightings.retain(|id, _| records.iter().any(|record| record.id == *id));
        for record in &records {
            let known = sightings.get(&record.id).copied();
            let sighting = match known {
                // (Noticed in the future: this computer's clock has been set back since.)
                Some(known) if known.seen == record.seen => Sighting { noticed: known.noticed.min(self.now), ..known },
                Some(known) => {
                    let ahead = record.seen - self.now;
                    Sighting { seen: record.seen, noticed: self.now, ahead: Some(known.ahead.map_or(ahead, |most| most.max(ahead))) }
                }
                None => Sighting { seen: record.seen, noticed: self.now, ahead: None },
            };
            sightings.insert(record.id.clone(), sighting);
            // (Going by this computer's clock: theirs may be off by any amount.)
            let seen = record.seen - sighting.ahead.unwrap_or(0);
            if self.now - seen < PLAYING_FRESH && self.now - sighting.noticed < PLAYING_FRESH {
                self.elsewhere.extend(record.playing.iter().map(|play| (play.item.clone(), record.name.clone())));
            }
            if record.seen - sighting.noticed > CLOCK_SLACK {
                self.ahead.insert(record.id.clone());
                self.trouble.get_or_insert_with(|| Trouble::new(TroubleKind::Clock, &record.name));
            }
            self.others_want.extend(record.wants.iter().cloned());
            most = most.max(record.items);
        }
        self.state.sightings = sightings;
        let here = self.remote.items().map_or(0, |items| items.len() as u32);
        if most > here {
            self.arriving = self.now - self.waiting_since("folder") < DAY;
        } else {
            self.state.waits.remove("folder");
        }
    }

    /// Commits that were being written when Wisp stopped: one that made it into the folder was
    /// synced, even though that wasn't remembered.
    pub fn finish_sending(&mut self) -> Result<(), SyncError> {
        for (key, commit) in std::mem::take(&mut self.state.sending) {
            let history = match self.remote.history(&key) {
                Ok(history) => history,
                Err(_) if self.remote.reachable() => {
                    // Its folder can't be opened: only this one has to wait.
                    self.state.sending.insert(key, commit);
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            let there = history.commits.iter().any(|known| known.id == commit.id);
            if !there && history.away + history.garbled > 0 {
                // It may be one of those: ask again next time.
                self.state.sending.insert(key, commit);
                continue;
            }
            if there && let Ok(manifest) = self.remote.get_bytes(&commit.manifest) {
                if commit.kind == ItemKind::Instance
                    && let Ok(version) = serde_json::from_slice::<InstanceManifest>(&manifest)
                {
                    let base = instances::next_base(self.ctx.prefs, self.store.base(&key), &version);
                    self.store.set_base(&key, &base)?;
                }
                let seed = serde_json::from_slice::<WorldManifest>(&manifest).ok().and_then(|manifest| manifest.notes.seed);
                self.remember(&key, &commit, &commit.content, seed, &manifest)?;
            }
        }
        self.save()
    }

    /// Copies in what other computers can't find and this one has.
    pub fn serve(&mut self) -> Result<(), SyncError> {
        if self.others_want.is_empty() {
            return Ok(());
        }
        let wanted: Vec<String> = self.others_want.iter().filter(|hash| hash.len() == 40).cloned().collect();
        let manifests: HashMap<String, String> = self.state.items.iter().filter_map(|(key, synced)| Some((synced.commit.as_ref()?.manifest.clone(), key.clone()))).collect();
        let mut put = 0;
        for hash in &wanted {
            self.going_on()?;
            if !self.may_put(hash) {
                continue;
            }
            let sent = manifests.get(hash).and_then(|key| self.store.sent(key));
            let done = if let Some(bytes) = sent.filter(|bytes| super::remote::sha1_hex(bytes) == *hash) {
                self.remote.replace_bytes(hash, &bytes)
            } else if self.ctx.snapshots.has_object(hash) {
                self.remote.put_compressed(hash, &self.ctx.snapshots.object_file(hash))
            } else {
                continue;
            };
            match done {
                Ok(true) => {
                    self.state.resent.insert(hash.clone(), self.now);
                    put += 1;
                }
                Ok(false) => {}
                // (No room to help the others with is no reason not to sync this computer.)
                Err(error) => {
                    self.cannot_write(SyncError::folder(error))?;
                    break;
                }
            }
        }
        self.told_of(put);
        Ok(())
    }

    /// Something that would have been nice to write to the folder couldn't be. That's said, and
    /// the rest goes on, unless the folder is gone altogether.
    pub fn cannot_write(&mut self, error: SyncError) -> Result<(), SyncError> {
        if matches!(error, SyncError::Stopped) || !self.remote.reachable() {
            return Err(error);
        }
        self.trouble = Some(super::engine::trouble_of(&error, &self.remote, self.state.folder.as_ref()));
        Ok(())
    }

    /// Whether a file another computer asks for should be written: it isn't there, or it is and
    /// they still can't use it (then once a day, since that may just be slow).
    fn may_put(&self, hash: &str) -> bool {
        !self.remote.has(hash) || self.state.resent.get(hash).is_none_or(|at| self.now - at > DAY || *at > self.now)
    }

    fn told_of(&mut self, put: usize) {
        if put > 0 {
            let files = if put == 1 { "a file".to_string() } else { format!("{put} files") };
            self.events.push(Event { at: self.now, kind: EventKind::Repaired, text: format!("Put {files} in the sync folder that another computer couldn't find."), key: None });
        }
    }

    // ── Waiting ──

    fn waited(&self, key: &str) -> i64 {
        self.state.waits.get(key).map_or(0, |since| (self.now - since).max(0))
    }

    /// Since when something has been waited for, starting now if it hasn't been.
    fn waiting_since(&mut self, key: &str) -> i64 {
        let since = self.state.waits.entry(key.to_string()).or_insert(self.now);
        // (A clock set back would make it wait forever.)
        *since = (*since).min(self.now);
        *since
    }

    fn wait(&mut self, key: &str, files: u32) -> ItemState {
        let since = self.waiting_since(key);
        self.waiting += files.max(1);
        ItemState::Waiting { files: files.max(1), since: Some(since), stuck: self.now - since > HOUR }
    }

    pub fn line(&self, history: History) -> Line {
        let mut line = Line { commits: history.commits, earlier: HashMap::new() };
        let earlier = line.torn().into_iter().filter_map(|commit| Some((commit.id.clone(), self.remote.notes(commit)?.ancestors?))).collect();
        line.earlier = earlier;
        line
    }

    // ── Remembering ──

    fn remember(&mut self, key: &str, commit: &Commit, content: &str, seed: Option<i64>, manifest: &[u8]) -> Result<(), SyncError> {
        self.store.set_sent(key, manifest)?;
        self.state.items.insert(
            key.to_string(),
            Synced { base: commit.id.clone(), content: content.to_string(), at: commit.at, device: commit.device_name.clone(), seed, commit: Some(commit.clone()) },
        );
        self.state.sending.remove(key);
        self.state.gone.remove(key);
        self.state.declined.remove(key);
        self.save()
    }

    /// Remembers a commit that's in the folder as the one this computer is at.
    fn at(&mut self, key: &str, commit: &Commit, content: &str, seed: Option<i64>) -> Result<ItemState, SyncError> {
        let manifest = self.remote.get_bytes(&commit.manifest)?;
        self.remember(key, commit, content, seed, &manifest)?;
        Ok(self.in_step(key))
    }

    /// Adds a commit whose files are all in the folder. It's written down first, so if Wisp stops
    /// in between, the next one knows whose it is.
    /// `base` is what an instance agrees on once the commit is there, and not a moment sooner:
    /// with only the commit missing, this computer's own changes would look like old news.
    fn send(&mut self, sending: &Sending, seed: Option<i64>, base: Option<&InstanceManifest>) -> Result<(), SyncError> {
        let commit = &sending.commit;
        self.state.sending.insert(commit.item.clone(), commit.clone());
        self.save()?;
        self.remote.write_commit(commit).map_err(SyncError::folder)?;
        if let Some(base) = base {
            self.store.set_base(&commit.item, base)?;
        }
        self.remember(&commit.item, commit, &commit.content, seed, &sending.manifest)
    }

    fn in_step(&self, key: &str) -> ItemState {
        match self.state.items.get(key) {
            Some(synced) => ItemState::Synced { at: synced.at, device: synced.device.clone() },
            None => ItemState::Pending { why: None },
        }
    }

    /// Whether something this big comes down by itself: up to a gigabyte always, and more while
    /// there's plenty of room (as much as a fifth of the free space, up to 16 GB).
    fn small_enough(&self, bytes: u64) -> bool {
        bytes <= BIG || self.free().is_some_and(|free| bytes <= (free / 5).min(16 * BIG))
    }

    /// What went wrong with one item, in words. Asking to stop isn't something wrong.
    fn failed(&mut self, key: &str, name: &str, error: SyncError) -> Result<ItemState, SyncError> {
        // The folder itself going away isn't about this one.
        if !self.remote.reachable() {
            return Err(error);
        }
        let fail = |message: &str, advice: &str| ItemState::Failed { message: message.to_string(), advice: (!advice.is_empty()).then(|| advice.to_string()) };
        let whole = |kind| Trouble::new(kind, &self.state.folder.as_ref().map_or_else(|| "the sync folder".to_string(), |folder| called(folder).to_string()));
        let (state, trouble) = match error {
            SyncError::Stopped => return Err(SyncError::Stopped),
            SyncError::Changing => (ItemState::Pending { why: Some("Something is changing it right now".into()) }, None),
            SyncError::Remote(RemoteError::Missing) => return Ok(self.wait(key, 1)),
            SyncError::NoRoom { needed, free } => (fail(&format!("{name} needs {} free here, and there's {}.", size(needed), size(free)), "Make some room on this computer, then sync again. Nothing was changed."), None),
            SyncError::FolderFull => (fail("The sync folder is full.", "Make some room in it, then sync again. Everything here is safe."), Some(whole(TroubleKind::FolderFull))),
            SyncError::NotAllowed => (fail("Wisp isn't allowed to write in the sync folder.", "Check the folder's permissions, or pick another one."), Some(whole(TroubleKind::NotAllowed))),
            SyncError::Io(error) if disk::is_full(&error) => (fail("This computer's disk is full.", "Make some room, then sync again. Nothing was changed."), Some(whole(TroubleKind::DiskFull))),
            SyncError::Io(error) if error.kind() == std::io::ErrorKind::PermissionDenied => (fail(&format!("Wisp isn't allowed to open one of its files: {error}"), "Close anything that has it open, or check its permissions, then sync again."), None),
            SyncError::Io(error) if error.kind() == std::io::ErrorKind::ResourceBusy => (ItemState::Pending { why: Some("Something is changing it right now".into()) }, None),
            SyncError::Odd(message) => (fail(&message, ""), None),
            other => (fail(&other.to_string(), "Wisp tries again at the next sync. Nothing was changed."), None),
        };
        if let ItemState::Failed { message, .. } = &state {
            let text = format!("{name}: {message}");
            self.note(EventKind::Problem, key, text);
        }
        if let Some(trouble) = trouble {
            self.trouble = Some(trouble);
        }
        Ok(state)
    }

    /// Says what's moving, and stops it when a game wants to start.
    fn progress(&self, key: &str, name: &str, direction: Direction, step: Step) -> impl Fn(u64, u64) -> Result<(), SyncError> + use<'a, 'c> {
        let (ctx, key, name) = (self.ctx, key.to_string(), name.to_string());
        move |done, total| {
            if (ctx.stop)() {
                (ctx.activity)(None);
                return Err(SyncError::Stopped);
            }
            (ctx.activity)((total > 0 && done < total).then(|| Activity { key: key.clone(), name: name.clone(), direction, done, total, step }));
            Ok(())
        }
    }

    fn placing(&self, key: &str, name: &str) -> impl Fn() + use<'a, 'c> {
        let (ctx, key, name) = (self.ctx, key.to_string(), name.to_string());
        move || (ctx.activity)(Some(Activity { key: key.clone(), name: name.clone(), direction: Direction::Down, done: 0, total: 1, step: Step::Placing }))
    }

    /// Makes the final state of an item into its line on the sync page.
    #[allow(clippy::too_many_arguments)]
    fn status(&mut self, key: &str, kind: ItemKind, name: String, instance: Option<&Instance>, world: Option<String>, state: ItemState) {
        // (Being played, or changed, says nothing about what's still missing.)
        if !matches!(state, ItemState::Waiting { .. } | ItemState::Pending { .. }) {
            self.state.waits.remove(key);
        }
        let history = self.remote.history(key).ok();
        if let Some(history) = &history {
            let unread = history.away + history.garbled;
            self.state.waits.retain(|wait, _| wait.strip_prefix(key).and_then(|rest| rest.strip_prefix(UNREAD)).is_none_or(|count| count.parse::<u32>().is_ok_and(|count| count <= unread)));
        }
        let commits = history.map(|history| history.commits).unwrap_or_default();
        self.statuses.push(ItemStatus {
            key: key.to_string(),
            kind,
            name,
            instance_id: instance.map(|instance| instance.id.clone()),
            instance_name: instance.map(|instance| instance.name.clone()),
            world,
            state,
            bytes: commits.iter().rev().find(|commit| !commit.removed).map(|commit| commit.bytes),
            versions: commits.iter().filter(|commit| !commit.removed).count() as u32,
        });
    }

    // ── Instances ──

    /// Gives every instance here a sync id: the id of the same instance in the cloud when one
    /// clearly is (same name, version and loader, not claimed by another instance here, and not
    /// one this computer had and removed), otherwise a new one. No new ones are made while that
    /// can't be told, so an instance never ends up in the cloud twice.
    pub fn link_instances(&mut self) -> Result<(), SyncError> {
        let mut locals = super::engine::instances_here(self.ctx.instances);
        locals.sort_by(|a, b| a.id.cmp(&b.id));
        let mut claimed: HashSet<String> = HashSet::new();
        let mut unlinked: Vec<Instance> = Vec::new();
        for instance in locals {
            // (Two with one sync id, however that came about: only one keeps it.)
            match &instance.sync_id {
                Some(id) if claimed.insert(id.clone()) => {}
                _ => unlinked.push(instance),
            }
        }
        if unlinked.is_empty() {
            return Ok(());
        }
        let mut sure = !self.arriving;
        let mut cloud: Vec<(String, InstanceManifest)> = Vec::new();
        for key in self.remote.items()?.into_iter().filter(|key| key.starts_with("i-")) {
            let sync_id = key.trim_start_matches("i-").to_string();
            if claimed.contains(&sync_id) || self.state.items.contains_key(&key) || self.state.declined.contains(&key) {
                continue;
            }
            let Ok(history) = self.remote.history(&key) else {
                sure = false;
                continue;
            };
            let unread = history.away + history.garbled > 0 || history.commits.is_empty();
            let line = self.line(history);
            match line.live().first() {
                Some(head) => match self.remote.get_json(&head.manifest) {
                    Ok(manifest) => cloud.push((sync_id, manifest)),
                    Err(_) => sure = false,
                },
                None => sure &= !unread,
            }
        }
        if !sure {
            sure = self.now - self.waiting_since("linking") >= DAY;
        } else {
            self.state.waits.remove("linking");
        }
        for instance in unlinked {
            let sync_id = match cloud.iter().position(|(_, manifest)| instances::looks_like(&instance, manifest)) {
                Some(index) => cloud.remove(index).0,
                None if sure => random_id(),
                None => continue,
            };
            // Whatever is remembered under this id was about another instance.
            self.forget_instance(&sync_id);
            self.save()?;
            self.ctx.instances.update(&instance.id, |instance| instance.sync_id = Some(sync_id)).map_err(|error| SyncError::Other(error.to_string()))?;
        }
        Ok(())
    }

    fn forget_instance(&mut self, sync_id: &str) {
        let (key, prefix) = (instance_key(sync_id), format!("w-{sync_id}-"));
        let ours = |other: &str| other == key || other.starts_with(&prefix);
        for item in self.state.items.keys().filter(|item| ours(item)).cloned().collect::<Vec<_>>() {
            self.state.items.remove(&item);
            self.store.forget_item(&item);
        }
        self.state.places.retain(|item, _| !ours(item));
        self.state.gone.retain(|item| !ours(item));
        self.state.waits.retain(|item, _| !ours(item.split(UNREAD).next().unwrap_or(item)));
    }

    pub fn instance(&mut self, key: &str, local: Option<&Instance>) -> Result<(), SyncError> {
        for _ in 0..4 {
            self.going_on()?;
            let latest = self.remote.history(key).ok().and_then(|history| history.commits.last().cloned()).map(|commit| commit.name.clone());
            let name = local.map(|instance| instance.name.clone()).or(latest).unwrap_or_else(|| "Instance".into());
            let next = match self.instance_step(key, local) {
                Ok(next) => next,
                Err(error) => Next::Done(self.failed(key, &name, error)?),
            };
            (self.ctx.activity)(None);
            match next {
                Next::Again => continue,
                Next::Nothing => return Ok(()),
                Next::Done(state) => {
                    // One that just arrived has a place here now.
                    let sync_id = key.trim_start_matches("i-");
                    let here = local.cloned().or_else(|| super::engine::instances_here(self.ctx.instances).into_iter().find(|instance| instance.sync_id.as_deref() == Some(sync_id)));
                    self.status(key, ItemKind::Instance, name, here.as_ref(), None, state);
                    return Ok(());
                }
            }
        }
        let state = self.wait(key, 1);
        self.status(key, ItemKind::Instance, local.map(|instance| instance.name.clone()).unwrap_or_else(|| "Instance".into()), local, None, state);
        Ok(())
    }

    fn instance_step(&mut self, key: &str, local: Option<&Instance>) -> Result<Next, SyncError> {
        let done = |state| Ok(Next::Done(state));
        if local.is_some_and(|instance| (self.ctx.playing)(&instance.id)) {
            return done(ItemState::Pending { why: Some("It's being played here".into()) });
        }
        // Its mods are put away here: neither side learns anything from that until they're back.
        if local.and_then(|instance| self.ctx.instances.dir_of(&instance.id)).is_some_and(|dir| crate::resting::is_resting(&dir)) {
            return done(ItemState::Pending { why: Some("It's resting here".into()) });
        }
        let history = self.remote.history(key)?;
        if history.newer {
            return done(ItemState::NeedsUpdate {});
        }
        let unread = history.away + history.garbled;
        let settled = self.waited(&if unread > 0 { unread_wait(key, unread) } else { key.to_string() }) >= DAY;
        if unread > 0 && !settled {
            return done(self.wait(&unread_wait(key, unread), unread));
        }
        let line = self.line(history);
        let synced = self.state.items.get(key).cloned();
        if let (Some(_), Some(synced)) = (local, &synced)
            && let Some(first) = plan::missing(&line, &synced.base, settled)
        {
            return if first == Plan::Lost { self.lost(key, local, None) } else { done(self.wait(key, 1)) };
        }
        let (heads, sure) = line.heads();
        if !sure && !settled {
            return done(self.wait(key, 1));
        }
        let live: Vec<Commit> = heads.iter().filter(|commit| !commit.removed).map(|commit| (*commit).clone()).collect();
        let mut parents: Vec<String> = live.iter().map(|commit| commit.id.clone()).collect();
        if live.is_empty() && !heads.is_empty() {
            if !(self.asked.contains(key) && local.is_some()) {
                return done(ItemState::Removed { device: heads[0].device_name.clone() });
            }
            parents = heads.iter().map(|commit| commit.id.clone()).collect();
        }
        if heads.is_empty() {
            match local {
                None if unread == 0 && !self.arriving => return Ok(Next::Nothing),
                None => return done(self.wait(key, 1)),
                Some(_) if self.arriving => return done(self.wait(key, 1)),
                Some(_) => {}
            }
        }
        let theirs = if live.is_empty() { None } else { Some(self.merged(&line, &parents, settled, 0)?) };
        for (hash, url) in theirs.iter().flat_map(instances::links) {
            self.state.known_files.insert(hash, Some(url));
        }
        match (local, theirs) {
            (Some(instance), theirs) => self.instance_merge(key, instance, &line, &live, parents, theirs, None),
            (None, Some(theirs)) => {
                let (head, bytes) = (&live[0], theirs.total_bytes());
                let asked = self.asked.contains(key);
                let declined = (synced.is_some() || self.state.declined.contains(key)) && !asked;
                if declined || !self.ctx.prefs.instances || theirs.definition.is_none() || (!self.small_enough(bytes) && !asked) {
                    return done(ItemState::CloudOnly { at: head.at, device: head.device_name.clone(), bytes, needs_instance: false });
                }
                // Everything it needs first; only then does it appear among the instances.
                let nothing = instances::nothing_here(self.ctx.prefs);
                let (_, wanted) = nothing.settle(None, Some(&theirs), self.ctx.data);
                let changes = Changes::between(&nothing, &wanted);
                if let Some(waiting) = self.gather(key, head.name.as_str(), &changes)?.1 {
                    return done(waiting);
                }
                self.forget_instance(key.trim_start_matches("i-"));
                self.state.declined.remove(key);
                self.save()?;
                let created = instances::create_from(self.ctx.instances, key.trim_start_matches("i-"), &theirs, self.now)?;
                self.instance_merge(key, &created, &line, &live, parents, Some(theirs), None)
            }
            (None, None) => Ok(Next::Nothing),
        }
    }

    /// The version the cloud's branches add up to. They're merged from where they parted, so one
    /// computer adding a mod while another adds a server gives both.
    pub fn merged(&self, line: &Line, heads: &[String], settled: bool, depth: u32) -> Result<InstanceManifest, SyncError> {
        let read = |id: &String| -> Result<InstanceManifest, SyncError> {
            let commit = line.get(id).ok_or(RemoteError::Missing)?;
            Ok(self.remote.get_json(&commit.manifest)?)
        };
        let mut heads: Vec<String> = heads.to_vec();
        heads.sort_by_key(|id| (std::cmp::Reverse(line.get(id).map_or(0, |commit| commit.at)), id.clone()));
        let Some((first, rest)) = heads.split_first() else { return Ok(InstanceManifest::default()) };
        let mut merged = read(first)?;
        let mut so_far = vec![first.clone()];
        for id in rest {
            let common: BTreeSet<String> = so_far.iter().flat_map(|known| line.common(known, id)).collect();
            let nearest: Vec<String> = line.nearest(common.into_iter().collect()).into_iter().filter(|id| line.get(id).is_some_and(|commit| !commit.removed)).collect();
            // Where they parted isn't known any more: then nothing counts as removed.
            let base = if nearest.is_empty() || depth > 8 {
                InstanceManifest::default()
            } else {
                match self.merged(line, &nearest, settled, depth + 1) {
                    Err(_) if settled => InstanceManifest::default(),
                    base => base?,
                }
            };
            merged = instances::merge(&base, &merged, &read(id)?, true);
            so_far.push(id.clone());
        }
        Ok(merged)
    }

    /// Gets what an instance update needs. The second value is set when something isn't there yet.
    fn gather(&mut self, key: &str, name: &str, changes: &Changes) -> Result<(instances::Gathered, Option<ItemState>), SyncError> {
        let progress = self.progress(key, name, Direction::Down, Step::Bringing);
        let gathered = instances::gather(changes, &self.remote, self.ctx.fetch, &self.store.downloads(), self.free(), &progress)?;
        let waiting = (!gathered.waiting.is_empty()).then(|| {
            self.wanted.extend(gathered.waiting.iter().cloned());
            self.wait(key, gathered.waiting.len() as u32)
        });
        Ok((gathered, waiting))
    }

    /// Brings an instance here and its version in the cloud together. With `back_to`, the
    /// instance goes to that version instead.
    #[allow(clippy::too_many_arguments)]
    pub fn instance_merge(&mut self, key: &str, instance: &Instance, line: &Line, live: &[Commit], parents: Vec<String>, theirs: Option<InstanceManifest>, back_to: Option<&InstanceManifest>) -> Result<Next, SyncError> {
        let dir = self.ctx.instances.dir_of(&instance.id).ok_or_else(|| SyncError::Other("that instance is gone".into()))?;
        let game_dir = dir.join(GAME_DIR);
        let mut cache = self.store.hash_cache();
        let looked = instances::look(instance, &dir, self.ctx.prefs, &mut cache, &mut self.state.known_files, self.ctx.fetch);
        cache.save();
        let here = looked?;
        self.serve_from(&here, &game_dir)?;

        let base: Option<InstanceManifest> = self.state.items.contains_key(key).then(|| self.store.base(key)).flatten();
        let (everyone, wanted) = match back_to {
            // As if nothing had been changed here since: that version wins everywhere.
            Some(version) => here.settle(Some(&here.manifest), Some(version), &game_dir),
            None => here.settle(base.as_ref(), theirs.as_ref(), &game_dir),
        };
        let from = live.first().filter(|head| head.device != self.state.device_id).map(|head| head.device_name.clone());
        let changes = Changes::between(&here, &wanted);
        if changes.any() {
            let (gathered, waiting) = self.gather(key, &instance.name, &changes)?;
            if let Some(waiting) = waiting {
                return Ok(Next::Done(waiting));
            }
            self.placing(key, &instance.name)();
            let hold = |work: &mut dyn FnMut()| (self.ctx.hold)(&instance.id, work);
            let placed = instances::place(self.ctx.instances, &instance.id, &here, &wanted, &changes, &gathered, &self.remote, &mut cache, &hold, self.now);
            cache.save();
            match placed? {
                Placed::Done => {}
                Placed::Playing => return Ok(Next::Done(ItemState::Pending { why: Some("It's being played here".into()) })),
                Placed::Waiting(files) => {
                    let count = files.len() as u32;
                    self.wanted.extend(files);
                    return Ok(Next::Done(self.wait(key, count)));
                }
            }
            if back_to.is_none() {
                let text = match from {
                    Some(device) => format!("Updated {} with what changed on {device}.", instance.name),
                    None => format!("Updated {}.", instance.name),
                };
                self.note(EventKind::Brought, key, text);
            }
        }

        let same = theirs.as_ref().is_some_and(|theirs| *theirs == everyone);
        let next_base = instances::next_base(self.ctx.prefs, base, &everyone);
        if same && live.len() == 1 {
            self.store.set_base(key, &next_base)?;
            return Ok(Next::Done(self.at(key, &live[0], &live[0].content, None)?));
        }
        let ancestors = line.ancestors_of(&parents);
        let sending = if same {
            instances::join(&self.remote, live, &everyone, ancestors)?
        } else if !here.resolved {
            // Modrinth couldn't be asked which mods it has, and copying every jar into the sync
            // folder instead would waste space: send it once Modrinth answers.
            return Ok(Next::Done(ItemState::Pending { why: Some("Modrinth couldn't be asked about its mods".into()) }));
        } else {
            let progress = self.progress(key, &instance.name, Direction::Up, Step::Sending);
            let device = self.state.device_id.clone();
            let who = self.who(&device);
            let notes = Notes { ancestors: Some(ancestors), ..Notes::default() };
            let sending = instances::prepare_upload(&self.remote, &game_dir, key, key.trim_start_matches("i-"), &here, &everyone, parents, &notes, &who, &progress)?;
            self.note(EventKind::Sent, key, format!("Sent {}.", instance.name));
            sending
        };
        self.send(&sending, None, Some(&next_base))?;
        Ok(Next::Done(self.in_step(key)))
    }

    /// Copies in files of this instance that another computer can't find.
    fn serve_from(&mut self, here: &Here, game_dir: &Path) -> Result<(), SyncError> {
        if self.others_want.is_empty() {
            return Ok(());
        }
        let sources: Vec<(String, PathBuf)> = here.sources(game_dir).into_iter().filter(|(hash, _)| self.others_want.contains(*hash)).map(|(hash, path)| (hash.to_string(), path)).collect();
        let mut put = 0;
        for (hash, path) in sources {
            if self.may_put(&hash) && self.remote.put_file(&hash, &path).map_err(SyncError::folder)? {
                self.state.resent.insert(hash, self.now);
                put += 1;
            }
        }
        self.told_of(put);
        Ok(())
    }

    // ── Worlds ──

    /// The worlds in an instance here, each with its key: usually worked out from its folder
    /// name, unless that name is another world's in the cloud, or is spelled differently there,
    /// or the folder was renamed.
    pub fn worlds_here(&mut self, instance: &Instance, sync_id: &str) -> Result<Vec<LocalWorld>, SyncError> {
        let Some(game_dir) = self.ctx.instances.game_dir(&instance.id) else { return Ok(Vec::new()) };
        let saves = game_dir.join(crate::worlds::SAVES);
        // Not being able to look isn't the same as there being none.
        match std::fs::read_dir(&saves) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        let mut worlds: Vec<LocalWorld> = crate::worlds::list_info(&game_dir)
            .into_iter()
            .filter_map(|info| {
                let dir = crate::worlds::world_dir(&game_dir, &info.folder)?;
                Some(LocalWorld { dir, name: info.name, key: String::new(), cloud_name: info.folder.clone(), folder: info.folder })
            })
            .collect();
        worlds.sort_by(|a, b| a.folder.cmp(&b.folder));
        let prefix = format!("w-{sync_id}-");
        let mut taken: HashSet<String> = HashSet::new();
        for (key, place) in self.state.places.iter().filter(|(key, _)| key.starts_with(&prefix)) {
            if let Some(world) = worlds.iter_mut().find(|world| world.key.is_empty() && (world.folder == place.folder || disk::same_file(&world.dir, &saves.join(&place.folder)))) {
                (world.key, world.cloud_name) = (key.clone(), place.name.clone());
                taken.insert(key.clone());
            }
        }
        let cloud: Vec<String> = self.remote.items()?.into_iter().filter(|key| key.starts_with(&prefix)).collect();
        let known = |state: &State, key: &str| cloud.iter().any(|other| other == key) || state.items.contains_key(key);
        let own: HashSet<String> = worlds.iter().filter(|world| world.key.is_empty()).map(|world| world_key(sync_id, &world.folder)).collect();
        let mut changed = false;
        for index in 0..worlds.len() {
            if !worlds[index].key.is_empty() {
                continue;
            }
            let (folder, dir) = (worlds[index].folder.clone(), worlds[index].dir.clone());
            let mut key = world_key(sync_id, &folder);
            let mut name = folder.clone();
            if taken.contains(&key) {
                // Its name in the cloud belongs to a world that's in another folder here.
                (key, name) = self.new_name(sync_id, &folder, &cloud);
            } else if !known(&self.state, &key) {
                // The same folder, spelled the way another computer spells it (capitals, accents)?
                let mut other = cloud.iter().filter(|other| !taken.contains(*other) && !own.contains(*other)).find_map(|other| {
                    let spelled = self.remote.history(other).ok()?.commits.last()?.world.clone()?;
                    disk::same_file(&saves.join(&spelled), &dir).then(|| (other.clone(), spelled))
                });
                if other.is_none() {
                    // Or one that's gone from here under its old name, and is just the same?
                    let gone: Vec<(String, Synced)> = self.state.items.iter().filter(|(key, _)| key.starts_with(&prefix) && !taken.contains(*key) && !own.contains(*key)).map(|(key, synced)| (key.clone(), synced.clone())).collect();
                    if !gone.is_empty()
                        && let Ok(scan) = self.ctx.snapshots.scan(&dir, &instance.id, &folder)
                    {
                        let content = content_hash(&scan.files);
                        other = gone.into_iter().find(|(_, synced)| synced.content == content).and_then(|(key, synced)| Some((key, synced.commit?.world?)));
                    }
                }
                if let Some(other) = other {
                    (key, name) = other;
                }
            }
            if name != folder {
                self.state.places.insert(key.clone(), Place { folder, name: name.clone() });
                changed = true;
            } else if self.state.places.remove(&key).is_some() {
                changed = true;
            }
            taken.insert(key.clone());
            (worlds[index].key, worlds[index].cloud_name) = (key, name);
        }
        if changed {
            self.save()?;
        }
        Ok(worlds)
    }

    /// A name nothing in the cloud has, for a world here whose own is another's.
    fn new_name(&self, sync_id: &str, folder: &str, cloud: &[String]) -> (String, String) {
        let base = own_name(folder, &self.ctx.device.name);
        for number in 1.. {
            let name = if number == 1 { base.clone() } else { format!("{base} {number}") };
            let key = world_key(sync_id, &name);
            if !cloud.contains(&key) && !self.state.items.contains_key(&key) && !self.state.places.contains_key(&key) {
                return (key, name);
            }
        }
        unreachable!("numbers don't run out")
    }

    /// Syncs every world of an instance.
    pub fn worlds(&mut self, instance: &Instance) -> Result<(), SyncError> {
        let Some(sync_id) = instance.sync_id.clone() else { return Ok(()) };
        let prefix = format!("w-{sync_id}-");
        let mut looks: BTreeMap<String, u32> = BTreeMap::new();
        let mut done: HashSet<String> = HashSet::new();
        'afresh: loop {
            let here = match self.worlds_here(instance, &sync_id) {
                Ok(here) => here,
                Err(error) => {
                    let key = instance_key(&sync_id);
                    self.failed(&key, &format!("{}'s worlds", instance.name), error)?;
                    return Ok(());
                }
            };
            let mut keys: BTreeSet<String> = here.iter().map(|world| world.key.clone()).collect();
            keys.extend(self.remote.items()?.into_iter().filter(|key| key.starts_with(&prefix)));
            for key in keys {
                if done.contains(&key) {
                    continue;
                }
                self.going_on()?;
                let local = here.iter().find(|world| world.key == key);
                let last = self.remote.history(&key).ok().and_then(|history| history.commits.last().cloned());
                let name = local.map(|world| world.name.clone()).or_else(|| last.as_ref().map(|commit| commit.name.clone())).unwrap_or_else(|| "World".into());
                let look = looks.entry(key.clone()).or_default();
                *look += 1;
                let next = if *look > 5 { Ok(Next::Done(self.wait(&key, 1))) } else { self.world_step(&key, instance, &sync_id, local) };
                (self.ctx.activity)(None);
                let state = match next {
                    Ok(Next::Again) => continue 'afresh,
                    Ok(Next::Nothing) => None,
                    Ok(Next::Done(state)) => Some(state),
                    Err(error) => Some(self.failed(&key, &name, error)?),
                };
                if let Some(state) = state {
                    let folder = local.map(|world| world.folder.clone()).or_else(|| self.state.places.get(&key).map(|place| place.folder.clone())).or_else(|| last.and_then(|commit| commit.world));
                    self.status(&key, ItemKind::World, name, Some(instance), folder, state);
                }
                done.insert(key);
            }
            return Ok(());
        }
    }

    fn world_step(&mut self, key: &str, instance: &Instance, sync_id: &str, local: Option<&LocalWorld>) -> Result<Next, SyncError> {
        let done = |state| Ok(Next::Done(state));
        if (self.ctx.playing)(&instance.id) {
            return done(ItemState::Pending { why: Some("It's being played here".into()) });
        }
        let history = self.remote.history(key)?;
        if history.newer {
            return done(ItemState::NeedsUpdate {});
        }
        let unread = history.away + history.garbled;
        let settled = self.waited(&if unread > 0 { unread_wait(key, unread) } else { key.to_string() }) >= DAY;
        if unread > 0 && !settled {
            return done(self.wait(&unread_wait(key, unread), unread));
        }
        if let Some(commit) = history.commits.iter().find(|commit| commit.world.as_deref().is_none_or(|world| world_key(sync_id, world) != key || world.contains(['/', '\\']) || world == ".." || world == ".")) {
            return Err(SyncError::Odd(format!("{}'s version of it says it belongs somewhere else, so Wisp leaves it alone.", commit.device_name)));
        }
        let line = self.line(history);
        let synced = self.state.items.get(key).cloned();
        let seen = match local {
            Some(world) => {
                if crate::worlds::is_open(&world.dir) {
                    return done(ItemState::Pending { why: Some("Minecraft has it open".into()) });
                }
                let scan = self.ctx.snapshots.scan(&world.dir, &instance.id, &world.folder)?;
                if let Some(link) = scan.odd.first() {
                    return Err(SyncError::Odd(format!("It has a link to somewhere else in it ({link}), which can't go to another computer. Put the files themselves there and it will sync.")));
                }
                Some(Seen { content: content_hash(&scan.files), files: scan.files, seed: crate::worlds::seed(&world.dir) })
            }
            None => None,
        };

        match (&seen, &synced, local) {
            (Some(seen), Some(synced), Some(world)) => {
                // Is it still the world this name stood for? It may have been deleted, and a new
                // one made with the same name.
                let known = seen.content == synced.content || line.commits.iter().any(|commit| !commit.removed && commit.content == seen.content);
                let same = seen.seed.is_some() && seen.seed == synced.seed;
                let other = seen.seed.is_some() && synced.seed.is_some() && !same;
                if !known && (other || (self.state.gone.contains(key) && !same)) {
                    self.split(key, sync_id, world, true)?;
                    return Ok(Next::Again);
                }
                if self.state.gone.remove(key) {
                    self.save()?;
                }
            }
            (None, Some(_), _) if self.state.gone.insert(key.to_string()) => self.save()?,
            _ => {}
        }

        let device = self.elsewhere.get(&instance_key(sync_id)).cloned();
        let Some(seen) = seen else { return self.world_elsewhere(key, instance, sync_id, &line, synced.is_some(), device) };
        let local = local.expect("a world that was looked at is here");
        let world = World { key, instance_id: &instance.id, instance_sync: sync_id, folder: &local.folder, cloud_name: &local.cloud_name, dir: &local.dir, name: &local.name };
        let mut decision = plan(&line, Local { content: Some(&seen.content), base: synced.as_ref().map(|synced| Base { id: &synced.base, content: &synced.content }) }, settled);
        if decision == Plan::Removed && self.asked.contains(key) {
            decision = Plan::Upload { parents: line.heads().0.iter().map(|commit| commit.id.clone()).collect() };
        }
        // Old versions are tidied from the oldest end on. One that's gone while the one before it
        // is still there wasn't tidied: it's missing, and nothing here is known to have replaced it.
        if let Some(base) = synced.as_ref().and_then(|synced| synced.commit.as_ref())
            && line.get(&base.id).is_none()
            && base.parents.iter().any(|parent| line.get(parent).is_some())
            && line.heads().0.iter().all(|head| line.before(&base.id, &head.id) != Before::Yes)
        {
            decision = Plan::Lost;
        }
        let commit = |id: &str| line.get(id).cloned().ok_or(SyncError::Remote(RemoteError::Missing));

        match decision {
            Plan::InStep => {
                self.keep_whole(key, &world, &seen)?;
                done(self.in_step(key))
            }
            Plan::Adopt { head } => done(self.at(key, &commit(&head)?, &seen.content, seen.seed)?),
            Plan::Upload { parents } => {
                if parents.is_empty() && self.arriving {
                    return done(self.wait(key, 1));
                }
                self.upload(&world, &line, parents, Vec::new())?;
                self.note(EventKind::Sent, key, format!("Sent {}.", local.name));
                done(self.in_step(key))
            }
            Plan::Download { head } => {
                let head = commit(&head)?;
                if let Some(device) = device {
                    return done(ItemState::InUse { device });
                }
                let theirs = worlds::seed_of(&self.remote, self.ctx.snapshots, &head);
                if let (Some(mine), Some(theirs)) = (synced.as_ref().and_then(|synced| synced.seed), theirs)
                    && mine != theirs
                {
                    // Another computer found that this name stood for two worlds, and kept the
                    // other one under it. This one has a name of its own now.
                    return self.moved(key, sync_id, local, &line, &seen);
                }
                let keep = if synced.as_ref().is_some_and(|synced| line.get(&synced.base).is_none() || self.put_aside(&line, &synced.base, &head.id)) { Keep::ForGood } else { Keep::Passing };
                self.bring(&world, &head, keep)
            }
            Plan::Join { heads } => {
                let tips = heads.iter().map(|id| commit(id)).collect::<Result<Vec<_>, _>>()?;
                self.tie(&line, &tips, &tips[0])?;
                Ok(Next::Again)
            }
            Plan::Conflict { heads } => self.clash(&world, local, &line, heads.iter().map(|id| commit(id)).collect::<Result<_, _>>()?, &seen, synced.as_ref(), device),
            Plan::Meet { head } => self.clash(&world, local, &line, vec![commit(&head)?], &seen, None, device),
            Plan::Removed => done(ItemState::Removed { device: line.heads().0.first().map(|commit| commit.device_name.clone()).unwrap_or_default() }),
            Plan::Lost => self.lost(key, Some(instance), Some((&world, &seen))),
            Plan::Wait => done(self.wait(key, 1)),
            Plan::New { .. } | Plan::Gone { .. } => Err(SyncError::Changing),
        }
    }

    /// A world that isn't on this computer.
    fn world_elsewhere(&mut self, key: &str, instance: &Instance, sync_id: &str, line: &Line, had: bool, playing: Option<String>) -> Result<Next, SyncError> {
        let Some(head) = line.live().first().map(|commit| (*commit).clone()) else {
            return Ok(match line.heads().0.first() {
                Some(_) => Next::Nothing,
                None if had => Next::Nothing,
                None => Next::Done(self.wait(key, 1)),
            });
        };
        let asked = self.asked.contains(key);
        let declined = (had || self.state.declined.contains(key)) && !asked;
        if declined || !self.ctx.prefs.worlds || (!self.small_enough(head.bytes) && !asked) || playing.is_some() {
            return Ok(Next::Done(ItemState::CloudOnly { at: head.at, device: head.device_name.clone(), bytes: head.bytes, needs_instance: false }));
        }
        let saves = self.saves(instance)?;
        let name = head.world.clone().unwrap_or_default();
        let there = |folder: &str| std::fs::symlink_metadata(saves.join(folder)).is_ok();
        let place = self.state.places.get(key).filter(|place| !there(&place.folder)).map(|place| place.folder.clone());
        let folder = match place {
            Some(folder) => folder,
            None if plain_path(&name).is_ok() && !there(&name) => name.clone(),
            // The name is another world's here, or this computer can't have it.
            None => crate::worlds::unused_name(&saves, &if there(&name) { own_name(&name, &head.device_name) } else { name.clone() }),
        };
        if folder == name { self.state.places.remove(key) } else { self.state.places.insert(key.to_string(), Place { folder: folder.clone(), name: name.clone() }) };
        self.save()?;
        let dir = saves.join(&folder);
        self.bring(&World { key, instance_id: &instance.id, instance_sync: sync_id, folder: &folder, cloud_name: &name, dir: &dir, name: &head.name }, &head, Keep::Passing)
    }

    fn saves(&self, instance: &Instance) -> Result<PathBuf, SyncError> {
        let saves = self.ctx.instances.game_dir(&instance.id).ok_or_else(|| SyncError::Other("that instance is gone".into()))?.join(crate::worlds::SAVES);
        disk::create_dir_all(&saves)?;
        Ok(saves)
    }

    /// A folder name for a world that's new everywhere: not taken here, and never used by one that
    /// has a history in the cloud or is remembered here (it would be taken for that one).
    pub fn fresh_name(&self, saves: &Path, sync_id: &str, name: &str) -> Result<String, SyncError> {
        let used: HashSet<String> = self.remote.items()?.into_iter().collect();
        let first = crate::worlds::unused_name(saves, name);
        let (stem, from) = match first.rsplit_once(" (").and_then(|(stem, number)| Some((stem, number.strip_suffix(')')?.parse::<u32>().ok()?))) {
            Some((stem, number)) => (stem.to_string(), number),
            None => (first.clone(), 1),
        };
        let free = |folder: &String| {
            let key = world_key(sync_id, folder);
            !used.contains(&key) && !self.state.items.contains_key(&key) && !self.state.places.contains_key(&key) && std::fs::symlink_metadata(saves.join(folder)).is_err()
        };
        let mut names = std::iter::once(first).chain((from.saturating_add(1)..).map(|number| format!("{stem} ({number})")));
        Ok(names.find(free).expect("there's always another number"))
    }

    /// Sends a world as it is now.
    pub fn upload(&mut self, world: &World, line: &Line, parents: Vec<String>, aside: Vec<String>) -> Result<(), SyncError> {
        let already: HashSet<String> = self.store.sent(world.key).and_then(|bytes| serde_json::from_slice::<WorldManifest>(&bytes).ok()).map(|manifest| manifest.files.into_iter().map(|file| file.hash).collect()).unwrap_or_default();
        let progress = self.progress(world.key, world.name, Direction::Up, Step::Sending);
        let notes = Notes { ancestors: Some(line.ancestors_of(&parents)), aside, ..Notes::default() };
        let device = self.state.device_id.clone();
        let who = self.who(&device);
        let sending = worlds::prepare_upload(&self.remote, self.ctx.snapshots, world, parents, notes, &already, &who, &progress)?;
        self.send(&sending, crate::worlds::seed(world.dir), None)?;
        self.prune(world);
        Ok(())
    }

    fn prune(&self, world: &World) {
        let _ = self.ctx.snapshots.prune(world.instance_id, world.folder, self.ctx.keep_restore_points.max(1));
    }

    /// Makes the world here a version from the folder.
    pub fn bring(&mut self, world: &World, commit: &Commit, keep: Keep) -> Result<Next, SyncError> {
        let state = match self.bring_only(world, commit, keep)? {
            Brought::Done(files) => {
                let state = self.at(world.key, commit, &content_hash(&files), crate::worlds::seed(world.dir))?;
                self.note(EventKind::Brought, world.key, format!("Brought {} from {}.", commit.name, commit.device_name));
                state
            }
            Brought::Waiting(files) => {
                let count = files.len() as u32;
                self.wanted.extend(files);
                self.wait(world.key, count)
            }
            Brought::Playing => ItemState::Pending { why: Some("It's being played here".into()) },
        };
        Ok(Next::Done(state))
    }

    /// The same, without remembering it as synced.
    pub fn bring_only(&mut self, world: &World, commit: &Commit, keep: Keep) -> Result<Brought, SyncError> {
        let progress = self.progress(world.key, &commit.name, Direction::Down, Step::Bringing);
        let fetched = match worlds::fetch(&self.remote, self.ctx.snapshots, world.dir, commit, self.free(), &progress)? {
            Ok(fetched) => fetched,
            Err(waiting) => return Ok(Brought::Waiting(waiting)),
        };
        let hold = |work: &mut dyn FnMut()| (self.ctx.hold)(world.instance_id, work);
        let placing = self.placing(world.key, &commit.name);
        let brought = worlds::place(self.ctx.snapshots, world, commit, fetched, keep, self.now, &hold, &|| self.going_on(), &placing)?;
        self.prune(world);
        Ok(brought)
    }

    fn tie(&mut self, line: &Line, tips: &[Commit], like: &Commit) -> Result<Sending, SyncError> {
        let ids: Vec<String> = tips.iter().map(|tip| tip.id.clone()).collect();
        let joined = worlds::join(&self.remote, &tips.iter().collect::<Vec<_>>(), like, line.ancestors_of(&ids))?;
        self.remote.write_commit(&joined.commit).map_err(SyncError::folder)?;
        Ok(joined)
    }

    /// Ties the branches back together after the player chose `like`, which is what's here now.
    pub fn tie_to(&mut self, line: &Line, tips: &[Commit], like: &Commit, world: &World) -> Result<(), SyncError> {
        let joined = self.tie(line, tips, like)?;
        let content = self.state.items.get(world.key).map_or_else(|| like.content.clone(), |synced| synced.content.clone());
        self.remember(world.key, &joined.commit, &content, crate::worlds::seed(world.dir), &joined.manifest)
    }

    /// Whether the way from `base` to `head` goes through a choice that put `base`'s side aside:
    /// then nobody's newest version has what's here in it.
    fn put_aside(&self, line: &Line, base: &str, head: &str) -> bool {
        let mut pending = vec![head.to_string()];
        let mut seen = HashSet::new();
        while let Some(id) = pending.pop() {
            let Some(commit) = line.get(&id) else { continue };
            if id == base || !seen.insert(id.clone()) || line.before(base, &id) != Before::Yes {
                continue;
            }
            let through: Vec<&String> = commit.parents.iter().filter(|parent| line.before(base, parent) == Before::Yes).collect();
            let notes = self.remote.notes(commit).unwrap_or_default();
            let aside = if notes.ancestors.is_some() {
                through.iter().all(|parent| notes.aside.contains(parent))
            } else {
                // An older Wisp doesn't say; its choice shows in what the versions hold.
                commit.parents.len() > 1 && through.iter().all(|parent| line.get(parent).is_some_and(|parent| parent.content != commit.content))
            };
            if !through.is_empty() && aside {
                return true;
            }
            pending.extend(commit.parents.iter().cloned());
        }
        false
    }

    /// This computer's world and the cloud's `tips` differ, and none of them came from another.
    #[allow(clippy::too_many_arguments)]
    fn clash(&mut self, world: &World, local: &LocalWorld, line: &Line, tips: Vec<Commit>, seen: &Seen, synced: Option<&Synced>, playing: Option<String>) -> Result<Next, SyncError> {
        let key = world.key;
        if let Some(device) = playing {
            return Ok(Next::Done(ItemState::InUse { device }));
        }
        // Different seeds are different worlds that happen to share a name.
        let seeds: Vec<Option<i64>> = tips.iter().map(|tip| worlds::seed_of(&self.remote, self.ctx.snapshots, tip)).collect();
        let keeper = (0..tips.len()).min_by_key(|index| (tips[*index].at, tips[*index].id.clone())).ok_or(SyncError::Changing)?;
        let movers: Vec<Commit> = (0..tips.len()).filter(|index| seeds[*index].is_some() && seeds[keeper].is_some() && seeds[*index] != seeds[keeper]).map(|index| tips[index].clone()).collect();
        if !movers.is_empty() {
            return self.separate(world, local, line, &tips, &tips[keeper].clone(), &movers, seen, synced);
        }
        let theirs = seeds.iter().flatten().next().copied();
        let known = seen.seed.is_some() && theirs.is_some();
        let settle = self.ctx.prefs.settle_conflicts;
        let others = names(tips.iter().map(|tip| tip.device_name.as_str()));
        if (known && seen.seed != theirs) || (synced.is_none() && !known && settle) {
            self.split(key, world.instance_sync, local, false)?;
            self.settled_as(key, format!("{} here and the one from {others} are different worlds with the same name. Both are kept.", world.name), EventKind::KeptBoth);
            return Ok(Next::Again);
        }
        let here_at = worlds::played(&seen.files);
        if !settle {
            let choices = tips.iter().map(|tip| Choice { commit: tip.id.clone(), device: tip.device_name.clone(), at: tip.at }).collect();
            return Ok(Next::Done(ItemState::Conflict { choices, here_at }));
        }

        // The same world, played in more than one place: the one played last goes on, if the
        // clocks can be trusted to tell which that is.
        let mine = !tips.iter().any(|tip| tip.content == seen.content) && synced.is_none_or(|synced| seen.content != synced.content);
        let latest = real_now() + CLOCK_SLACK;
        let mut sure = !mine || (here_at.is_some_and(|at| at <= latest) && synced.is_none_or(|synced| synced.at <= self.now + CLOCK_SLACK));
        let mut played: Vec<i64> = Vec::new();
        for tip in &tips {
            let at = match self.remote.notes(tip).and_then(|notes| notes.played) {
                Some(at) => at,
                None => worlds::played(&self.remote.get_json::<WorldManifest>(&tip.manifest)?.files).unwrap_or(tip.at),
            };
            let in_order = tip.parents.iter().filter_map(|parent| line.get(parent)).all(|parent| parent.at <= tip.at + CLOCK_SLACK);
            sure &= at <= latest && in_order && tip.at <= self.now + CLOCK_SLACK && !self.ahead.contains(&tip.device);
            played.push(at);
        }
        if !sure {
            let text = format!("{} changed here and on {others}, and the clocks don't agree on which was played last. Both are kept, as separate worlds.", world.name);
            if mine {
                self.split(key, world.instance_sync, local, false)?;
                self.settled_as(key, text, EventKind::KeptBoth);
                return Ok(Next::Again);
            }
            let movers: Vec<Commit> = tips.iter().filter(|tip| tip.content != tips[keeper].content).cloned().collect();
            if !movers.is_empty() {
                return self.separate(world, local, line, &tips, &tips[keeper].clone(), &movers, seen, synced);
            }
        }
        let best = (0..tips.len()).max_by_key(|index| (played[*index], tips[*index].id.clone())).ok_or(SyncError::Changing)?;
        let winner = tips[best].clone();
        if mine && here_at.is_some_and(|here| here >= played[best]) {
            let ids: Vec<String> = tips.iter().map(|tip| tip.id.clone()).collect();
            self.upload(world, line, ids.clone(), ids)?;
            self.settled_as(key, format!("{} changed here and on {others}. Kept this computer's copy, played later; {others}'s stays in its restore points.", world.name), EventKind::Settled);
            return Ok(Next::Done(self.in_step(key)));
        }
        if winner.content != seen.content {
            let passing = !mine && synced.is_some_and(|synced| line.before(&synced.base, &winner.id) == Before::Yes && !self.put_aside(line, &synced.base, &winner.id));
            let brought = self.bring(world, &winner, if passing { Keep::Passing } else { Keep::ForGood })?;
            if !matches!(&brought, Next::Done(ItemState::Synced { .. })) {
                return Ok(brought);
            }
        }
        if tips.len() > 1 {
            let joined = self.tie(line, &tips, &winner)?;
            let content = self.state.items.get(key).filter(|synced| synced.base == winner.id).map_or_else(|| winner.content.clone(), |synced| synced.content.clone());
            self.remember(key, &joined.commit, &content, crate::worlds::seed(world.dir), &joined.manifest)?;
        }
        let from = &winner.device_name;
        let text = if mine { format!("{} changed here and on {others}. Kept {from}'s copy, played later; this computer's is a restore point.", world.name) } else { format!("{} changed on {others}. Kept {from}'s copy, played later.", world.name) };
        self.settled_as(key, text, EventKind::Settled);
        Ok(Next::Done(self.in_step(key)))
    }

    fn settled_as(&mut self, key: &str, text: String, kind: EventKind) {
        self.settled.push(text.clone());
        self.note(kind, key, text);
    }

    /// Gives the world here a name of its own in the cloud, away from `key`. With `gone`, the
    /// world `key` stands for was deleted here before: it stays away. Otherwise it comes here
    /// too, beside this one.
    fn split(&mut self, key: &str, sync_id: &str, local: &LocalWorld, gone: bool) -> Result<(), SyncError> {
        let cloud = self.remote.items()?;
        let (own, name) = self.new_name(sync_id, &local.folder, &cloud);
        self.state.places.remove(key);
        self.state.places.insert(own, Place { folder: local.folder.clone(), name });
        if gone {
            self.state.gone.insert(key.to_string());
        } else {
            self.state.items.remove(key);
            self.state.gone.remove(key);
            self.store.forget_item(key);
        }
        self.save()
    }

    /// Several worlds were sent under one name at the same time. One keeps it (the same one on
    /// whichever computer sorts this out), the others get names of their own.
    #[allow(clippy::too_many_arguments)]
    fn separate(&mut self, world: &World, local: &LocalWorld, line: &Line, tips: &[Commit], keeper: &Commit, movers: &[Commit], seen: &Seen, synced: Option<&Synced>) -> Result<Next, SyncError> {
        let mut ours = None;
        for mover in movers {
            // (Its files are all it needs, and they're in the folder already.)
            let start = own_start(mover);
            self.remote.write_commit(&start).map_err(SyncError::folder)?;
            let seed = worlds::seed_of(&self.remote, self.ctx.snapshots, mover);
            let mine = seen.content == mover.content || synced.is_some_and(|synced| line.before(&synced.base, &mover.id) == Before::Yes && line.before(&synced.base, &keeper.id) != Before::Yes) || (seed.is_some() && seed == seen.seed);
            if mine && seen.content != keeper.content {
                ours = Some((start, mover.content.clone()));
            }
        }
        self.tie(line, tips, keeper)?;
        if let Some((start, content)) = ours {
            if seen.content == content {
                self.rename_to(world.key, local, &start, &content, seen.seed)?;
            } else {
                self.state.places.remove(world.key);
                self.state.places.insert(start.item.clone(), Place { folder: local.folder.clone(), name: start.world.clone().unwrap_or_default() });
                self.state.items.remove(world.key);
                self.state.gone.remove(world.key);
                self.store.forget_item(world.key);
                self.save()?;
            }
        }
        let text = format!("{} was made on {} separately, with the same name. They're kept as separate worlds.", world.name, names(tips.iter().map(|tip| tip.device_name.as_str())));
        self.settled_as(world.key, text, EventKind::KeptBoth);
        Ok(Next::Again)
    }

    /// The world here goes on under the name another computer gave it.
    fn rename_to(&mut self, key: &str, local: &LocalWorld, start: &Commit, content: &str, seed: Option<i64>) -> Result<(), SyncError> {
        let manifest = self.remote.get_bytes(&start.manifest)?;
        self.state.places.remove(key);
        self.state.places.insert(start.item.clone(), Place { folder: local.folder.clone(), name: start.world.clone().unwrap_or_default() });
        self.state.items.remove(key);
        self.state.gone.remove(key);
        self.store.forget_item(key);
        self.remember(&start.item, start, content, seed, &manifest)
    }

    /// The name this world went by is another world's now.
    fn moved(&mut self, key: &str, sync_id: &str, local: &LocalWorld, line: &Line, seen: &Seen) -> Result<Next, SyncError> {
        let base = self.state.items.get(key).cloned();
        let sent = base.as_ref().and_then(|synced| line.get(&synced.base).or(synced.commit.as_ref())).map(own_start);
        if let Some(start) = sent
            && self.remote.history(&start.item)?.commits.iter().any(|commit| commit.id == start.id)
        {
            self.rename_to(key, local, &start, &start.content.clone(), seen.seed)?;
        } else {
            self.split(key, sync_id, local, false)?;
        }
        Ok(Next::Again)
    }

    /// The version this computer last synced went missing from the folder, with nothing after it.
    /// It's put back, so that an older one doesn't pass for the newest.
    fn lost(&mut self, key: &str, instance: Option<&Instance>, world: Option<(&World, &Seen)>) -> Result<Next, SyncError> {
        let waited = self.waited(key);
        if waited < LOST_AFTER {
            return Ok(Next::Done(self.wait(key, 1)));
        }
        let synced = self.state.items.get(key).cloned();
        let whole = match synced.as_ref().and_then(|synced| synced.commit.clone()).zip(self.store.sent(key)) {
            Some((commit, manifest)) => self.put_back(&manifest, instance, world)? && {
                let whole = self.remote.replace_bytes(&commit.manifest, &manifest).map_err(SyncError::folder)?;
                if whole {
                    self.remote.write_commit(&commit).map_err(SyncError::folder)?;
                }
                whole
            },
            None => false,
        };
        self.state.waits.remove(key);
        if whole {
            self.note(EventKind::Repaired, key, format!("{} had gone missing from the sync folder. Put it back.", synced.and_then(|synced| synced.commit).map_or_else(|| "A version".into(), |commit| commit.name)));
        } else {
            // Not all of it is here any more: then this copy meets what's in the folder afresh.
            self.state.items.remove(key);
            self.store.forget_item(key);
        }
        self.save()?;
        Ok(Next::Again)
    }

    /// Puts a version's files (back) in the folder. False when some aren't on this computer.
    fn put_back(&mut self, manifest: &[u8], instance: Option<&Instance>, world: Option<(&World, &Seen)>) -> Result<bool, SyncError> {
        let mut here: HashMap<String, PathBuf> = HashMap::new();
        let mut needed: Vec<(String, u64)> = Vec::new();
        if let Some((world, seen)) = world {
            here.extend(seen.files.iter().map(|file| (file.hash.clone(), world.dir.join(&file.path))));
            let Ok(manifest) = serde_json::from_slice::<WorldManifest>(manifest) else { return Ok(false) };
            needed.extend(manifest.files.into_iter().map(|file| (file.hash, file.size)));
        } else if let Some(instance) = instance {
            let Some(dir) = self.ctx.instances.dir_of(&instance.id) else { return Ok(false) };
            let mut cache = self.store.hash_cache();
            let looked = instances::look(instance, &dir, self.ctx.prefs, &mut cache, &mut self.state.known_files, self.ctx.fetch)?;
            here.extend(looked.sources(&dir.join(GAME_DIR)).into_iter().map(|(hash, path)| (hash.to_string(), path)));
            let Ok(manifest) = serde_json::from_slice::<InstanceManifest>(manifest) else { return Ok(false) };
            needed.extend(manifest.file_sections().into_iter().filter_map(|(_, files)| files).flat_map(|files| files.values()).filter(|file| file.url.is_none()).map(|file| (file.hash.clone(), file.size)));
        }
        let mut whole = true;
        for (hash, size) in needed {
            self.going_on()?;
            if self.remote.has_whole(&hash, size) {
                continue;
            }
            let kept = self.ctx.snapshots.has_object(&hash) && self.remote.put_compressed(&hash, &self.ctx.snapshots.object_file(&hash)).map_err(SyncError::folder)?;
            whole &= kept || match here.get(&hash) {
                Some(path) => self.remote.put_file(&hash, path).map_err(SyncError::folder)?,
                None => false,
            };
        }
        Ok(whole)
    }

    /// Once a day: whether the folder still has every file of a world that's in step.
    fn keep_whole(&mut self, key: &str, world: &World, seen: &Seen) -> Result<(), SyncError> {
        if self.now - self.state.last_check < DAY && self.state.last_check <= self.now {
            return Ok(());
        }
        let Some(manifest) = self.store.sent(key) else { return Ok(()) };
        let gone = serde_json::from_slice::<WorldManifest>(&manifest).is_ok_and(|manifest| manifest.files.iter().any(|file| !self.remote.has(&file.hash)));
        if gone && self.put_back(&manifest, None, Some((world, seen)))? {
            self.remote.settle().map_err(SyncError::folder)?;
            self.note(EventKind::Repaired, key, format!("Some of {}'s files had gone missing from the sync folder. Put them back.", world.name));
        }
        Ok(())
    }

    // ── Afterwards ──

    /// Clears out history nobody needs, about once a week, and only when this computer has a
    /// full and recent picture of the folder.
    pub fn tidy(&mut self) -> Result<(), SyncError> {
        let since = self.now - self.state.last_tidy;
        if (0..7 * DAY).contains(&since) {
            return Ok(());
        }
        let recent = self.state.last_synced.is_some_and(|at| (0..30 * DAY).contains(&(self.now - at)));
        if since < 0 || !recent {
            // The clock jumped, or it was away for long: look again in a week.
            self.state.last_tidy = self.now;
            return Ok(());
        }
        if self.waiting > 0 || self.arriving {
            return Ok(());
        }
        let remote = &self.remote;
        let tidied = remote.tidy(self.now, &self.store.unused(), |commit| match commit.kind {
            ItemKind::World => remote.get_json::<WorldManifest>(&commit.manifest).ok().map(|manifest| manifest.files.into_iter().map(|file| file.hash).collect()),
            ItemKind::Instance => remote.get_json::<InstanceManifest>(&commit.manifest).ok().map(|manifest| instances::stored_hashes(&manifest)),
        });
        if let Ok(tidied) = tidied
            && tidied.done
        {
            self.store.set_unused(&tidied.unused)?;
            self.state.last_tidy = self.now;
        }
        Ok(())
    }
}

/// "Desktop", "Desktop and Laptop".
fn names<'n>(names: impl Iterator<Item = &'n str>) -> String {
    let mut all: Vec<&str> = Vec::new();
    for name in names {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all.join(" and ")
}

pub(super) fn size(bytes: u64) -> String {
    let megabytes = bytes as f64 / 1_000_000.0;
    if megabytes >= 1000.0 { format!("{:.1} GB", megabytes / 1000.0) } else { format!("{} MB", megabytes.ceil().max(1.0)) }
}
