//! Playing with the same setup as a friend (see `wisp_core::setups`): the instances shared with
//! friends are looked over every couple of minutes and what changed is sent; the ones followed
//! are brought up to date when their player presses Play.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as SyncMutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use wisp_core::applog::Category as LogCategory;
use wisp_core::home::instance_label;
use wisp_core::instances::{Instance, NewInstance};
use wisp_core::launch::Progress;
use wisp_core::modpack::{self, InstallUpdate};
use wisp_core::notifications::{Action, Category, Notification, Target};
use wisp_core::setups::{self, Arrived, Brought, Following, Setup, Setups, Shared, With};
use wisp_core::social::Message;

use crate::instance_page::{instance_and_dir, keep_every_world, not_running, scanned};
use crate::library::{self, busy};
use crate::{INSTALL_EVENT, InstallEvent, Installs, Launches, Network, Paths, SettingsState, current_settings, notifications, now_ms, social};

/// Sent when what's shared or followed changed.
pub const SETUPS_EVENT: &str = "setups";
const BETWEEN_LOOKS: Duration = Duration::from_secs(120);
/// A friend who's online and hasn't said they have the newest gets it again after this long.
const SEND_AGAIN_MS: i64 = 10 * 60 * 1000;

pub struct SetupsState {
    path: PathBuf,
    data: SyncMutex<Setups>,
    /// One look at a time.
    looking: tokio::sync::Mutex<()>,
}

impl SetupsState {
    pub fn new(data_dir: &Path) -> Self {
        let path = data_dir.join("setups.json");
        Self { data: SyncMutex::new(Setups::load(&path)), path, looking: tokio::sync::Mutex::new(()) }
    }

    fn read<T>(&self, read: impl FnOnce(&Setups) -> T) -> T {
        read(&self.data.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    fn change<T>(&self, change: impl FnOnce(&mut Setups) -> T) -> T {
        let mut data = self.data.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let result = change(&mut data);
        let _ = data.save(&self.path);
        result
    }
}

fn changed(app: &AppHandle) {
    let _ = app.emit(SETUPS_EVENT, ());
}

fn log(text: &str) {
    crate::logs::info(LogCategory::Friends, "setups", text);
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        loop {
            look(&app).await;
            tokio::time::sleep(BETWEEN_LOOKS).await;
        }
    });
}

/// Someone came online: they may have missed something.
pub fn greet(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Their own answer to our hello comes first.
        tokio::time::sleep(Duration::from_secs(5)).await;
        look(&app).await;
    });
}

/// Sends friends what changed in the instances shared with them, and lets go of what's over.
async fn look(app: &AppHandle) {
    if !social::is_on(app) {
        return;
    }
    let state = app.state::<SetupsState>();
    let Ok(_looking) = state.looking.try_lock() else { return };
    let instances = app.state::<Paths>().instances();
    // Deleted instances and people who aren't friends any more.
    let (shared, following) = state.read(|data| (data.shared.clone(), data.following.clone()));
    for one in &following {
        let gone = one.instance_id.as_ref().is_some_and(|id| instances.get(id).is_none());
        let friend = social::is_friend(app, &one.from);
        if gone || !friend {
            state.change(|data| data.ended(&one.from, &one.setup.id));
            if friend {
                let _ = social::send(app, &one.from, &Message::SetupHave { id: one.setup.id.clone(), rev: one.applied, following: Some(false) }).await;
            }
            changed(app);
        }
    }
    for one in shared {
        let Some(instance) = instances.get(&one.instance_id) else {
            for with in &one.with {
                let _ = social::send(app, &with.code, &Message::SetupEnded { id: one.id.clone() }).await;
            }
            state.change(|data| data.shared.retain(|shared| shared.id != one.id));
            changed(app);
            continue;
        };
        if let Err(error) = send_changes(app, &instance, one).await {
            crate::logs::noise(LogCategory::Friends, "setups", &format!("Couldn't share the changes to {}: {error}", instance.name));
        }
    }
}

async fn send_changes(app: &AppHandle, instance: &Instance, shared: Shared) -> Result<(), String> {
    // While it rests its list of mods is empty, but nothing changed.
    if instance.resting.is_some() {
        return Ok(());
    }
    let (state, paths, network) = (app.state::<SetupsState>(), app.state::<Paths>(), app.state::<Network>());
    let dir = paths.instances().dir_of(&instance.id).ok_or("It's gone.")?;
    let scan = scanned(&network, &dir).await?;
    let mut setup = Setup::of(&shared.id, instance, &scan);
    let fingerprint = setup.fingerprint();
    let now = now_ms();
    let rev = if fingerprint == shared.fingerprint { shared.rev } else { now.max(shared.rev + 1) };
    setup.rev = rev;
    let mut sent = Vec::new();
    let mut failed = None;
    for with in shared.with.iter().filter(|with| with.following != Some(false) && with.has < rev && social::is_friend(app, &with.code)) {
        // Once for each version; again only when they're there to get it and haven't said they did.
        if with.sent_at >= rev && !(social::is_online(app, &with.code) && now - with.sent_at > SEND_AGAIN_MS) {
            continue;
        }
        let parts = setup.parts();
        let count = parts.len() as u32;
        let mut all = true;
        for (part, setup) in parts.into_iter().enumerate() {
            if let Err(error) = social::send(app, &with.code, &Message::Setup { setup, part: part as u32, parts: count }).await {
                failed = Some(error);
                all = false;
                break;
            }
        }
        if all {
            sent.push(with.code.clone());
        }
    }
    state.change(|data| {
        if let Some(kept) = data.shared.iter_mut().find(|kept| kept.id == shared.id) {
            kept.rev = rev;
            kept.fingerprint = fingerprint;
            for with in kept.with.iter_mut().filter(|with| sent.contains(&with.code)) {
                with.sent_at = now.max(rev);
            }
        }
    });
    if !sent.is_empty() {
        log(&format!("Sent {}'s setup ({} files) to {} friends", instance.name, setup.files.len(), sent.len()));
        changed(app);
    }
    failed.map_or(Ok(()), Err)
}

// ── What friends' Wisps say ──

pub fn arrived(app: &AppHandle, from: String, setup: Setup, part: u32, parts: u32) {
    let (id, rev, name, files) = (setup.id.clone(), setup.rev, setup.name.clone(), setup.modpack.as_ref().map(|pack| pack.title.clone()));
    let label = format!("{} {}", setup.loader.display_name(), setup.game_version);
    let state = app.state::<SetupsState>();
    let what = state.change(|data| data.arrive(&from, setup, part, parts, now_ms()));
    let whole = match what {
        Arrived::Nothing => state.read(|data| data.whole().any(|one| one.from == from && one.setup.id == id && one.setup.rev == rev)),
        _ => true,
    };
    if whole {
        let (handle, from, id) = (app.clone(), from.clone(), id.clone());
        let following = state.read(|data| data.whole().any(|one| one.from == from && one.setup.id == id && one.instance_id.is_some())).then_some(true);
        tauri::async_runtime::spawn(async move {
            let _ = social::send(&handle, &from, &Message::SetupHave { id, rev, following }).await;
        });
        changed(app);
    }
    if what == Arrived::Offered {
        let now = now_ms();
        let friend = social::friend_name(app, &from);
        let count = state.read(|data| data.whole().find(|one| one.from == from && one.setup.id == id).map_or(0, |one| one.setup.files.len()));
        let from_pack = files.filter(|title| !title.is_empty()).map(|title| format!(", from {title}")).unwrap_or_default();
        notifications::push(
            app,
            Notification::new(format!("setup:{from}:{id}"), Category::Invites, format!("{friend} shared {name} with you"), now)
                .body(format!("{label}, {} mods and packs{from_pack}. Your copy keeps up with theirs.", count))
                .actor(&from)
                .target(Target::Friends)
                .action(Action::GetSetup { code: from.clone(), setup_id: id }),
            false,
        );
    }
}

pub fn answered(app: &AppHandle, from: &str, id: &str, rev: i64, following: Option<bool>) {
    let state = app.state::<SetupsState>();
    let news = state.change(|data| data.answered(from, id, rev, following));
    if news && following == Some(true) {
        let instance = state.read(|data| data.shared.iter().find(|shared| shared.id == id).map(|shared| shared.instance_id.clone()));
        if let Some(instance) = instance.and_then(|id| app.state::<Paths>().instances().get(&id)) {
            let now = now_ms();
            notifications::push(
                app,
                Notification::new(format!("setup-taken:{from}:{id}"), Category::Invites, format!("{} has {} now", social::friend_name(app, from), instance.name), now)
                    .body("What you change in it reaches them the next time they play.")
                    .actor(from)
                    .target(Target::Instance { instance_id: instance.id }),
                false,
            );
        }
    }
    changed(app);
}

pub fn ended(app: &AppHandle, from: &str, id: &str) {
    let Some(one) = app.state::<SetupsState>().change(|data| data.ended(from, id)) else { return };
    notifications::settle(app, |action| matches!(action, Action::GetSetup { code, setup_id } if code == from && setup_id == id));
    if let Some(instance_id) = one.instance_id {
        let now = now_ms();
        notifications::push(
            app,
            Notification::new(format!("setup-ended:{from}:{id}"), Category::Invites, format!("{} stopped sharing {}", social::friend_name(app, from), one.setup.name), now)
                .body("Your copy stays, and is all yours now.")
                .actor(from)
                .target(Target::Instance { instance_id }),
            false,
        );
    }
    changed(app);
}

// ── Bringing changes in ──

/// What pressing Play brought in.
pub struct InPlace {
    pub instance: Instance,
    pub from: String,
    pub brought: Brought,
    /// "Fabric 26.4", when the version changed too.
    pub moved_to: Option<String>,
    /// The player's own mods without a build for that yet: off until there is one.
    pub own_off: Vec<String>,
}

/// Whether an instance follows a friend's and something changed there.
pub fn has_changes(app: &AppHandle, instance_id: &str) -> bool {
    app.try_state::<SetupsState>().is_some_and(|state| state.read(|data| data.followed_by(instance_id).is_some_and(|one| one.applied < one.setup.rev)))
}

/// Brings a following instance up to date with its friend's, if anything changed. The instance
/// mustn't be running.
pub async fn bring_in(app: &AppHandle, instance_id: &str, progress: &Arc<Progress>) -> Result<Option<InPlace>, String> {
    let Some(one) = app.state::<SetupsState>().read(|data| data.followed_by(instance_id).filter(|one| one.applied < one.setup.rev).cloned()) else {
        return Ok(None);
    };
    let (instance, _) = instance_and_dir(&app.state::<Paths>(), instance_id)?;
    put_in(app, instance, &one, false, progress).await.map(Some)
}

async fn put_in(app: &AppHandle, before: Instance, one: &Following, first: bool, progress: &Arc<Progress>) -> Result<InPlace, String> {
    let _files = wisp_core::cleanup::hold_files().await;
    let (paths, network) = (app.state::<Paths>(), app.state::<Network>());
    let setup = &one.setup;
    let instances = paths.instances();
    let dir = instances.dir_of(&before.id).ok_or("It's gone.")?;
    let moves = before.game_version != setup.game_version || before.loader != setup.loader;
    if moves && !first {
        keep_every_world(app, &before.id, &dir, &format!("Before moving to {}", setup.game_version)).await?;
    }
    let concurrency = current_settings(&app.state::<SettingsState>()).concurrent_downloads as usize;
    let brought = setups::bring(&network.downloads, &dir, setup, &one.brought, first, concurrency, progress, now_ms()).await.map_err(|error| error.to_string())?;
    let mut own_off = Vec::new();
    let instance = instances
        .update(&before.id, |stored| {
            stored.game_version = setup.game_version.clone();
            stored.loader = setup.loader;
            stored.loader_version = setup.loader_version.clone();
        })
        .map_err(|error| error.to_string())?;
    if moves && !first {
        let key = wisp_core::curseforge::api_key(&current_settings(&app.state::<SettingsState>()).curseforge_api_key);
        match setups::move_own(&network.downloads, &instance, &dir, setup, concurrency, key.as_deref(), now_ms()).await {
            Ok(moved) if !moved.turned_off.is_empty() => own_off = moved.turned_off,
            Ok(_) => {}
            Err(error) => log(&format!("Couldn't move {}'s own mods along: {error}", instance.name)),
        }
        library::note_event(app, Some(&instance.id), None, wisp_core::journal::Event::VersionChanged { from: instance_label(&before), to: instance_label(&instance) });
    }
    app.state::<SetupsState>().change(|data| {
        if let Some(kept) = data.following.iter_mut().find(|kept| kept.from == one.from && kept.setup.id == setup.id) {
            kept.instance_id = Some(instance.id.clone());
            kept.applied = setup.rev;
            kept.brought = brought.files.clone();
        }
    });
    log(&format!("{} follows {}'s: {} in, {} out, {} not on Modrinth any more", instance.name, social::friend_name(app, &one.from), brought.added, brought.removed, brought.lost.len()));
    changed(app);
    library::journal_changed(app);
    Ok(InPlace { moved_to: (moves && !first).then(|| instance_label(&instance)), instance, from: one.from.clone(), brought, own_off })
}

/// Says what came in, where the player will see it.
pub fn tell(app: &AppHandle, done: &InPlace) {
    let mut parts = Vec::new();
    if let Some(version) = &done.moved_to {
        parts.push(format!("It runs {version} now."));
    }
    let count = |n: usize, what: &str| if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") };
    if done.brought.added > 0 {
        parts.push(format!("{} new or changed.", count(done.brought.added, "file")));
    }
    if done.brought.removed > 0 {
        parts.push(format!("{} out.", count(done.brought.removed, "file")));
    }
    if !done.brought.lost.is_empty() {
        parts.push(format!("Not on Modrinth any more: {}.", done.brought.lost.join(", ")));
    }
    if !done.own_off.is_empty() {
        parts.push(format!("Yours without a build for it yet, so off: {}.", done.own_off.join(", ")));
    }
    if parts.is_empty() {
        return;
    }
    let now = now_ms();
    let notification = Notification::new(format!("setup-in:{}:{now}", done.instance.id), Category::System, format!("{}'s changes are in {}", social::friend_name(app, &done.from), done.instance.name), now)
        .body(parts.join(" "))
        .target(Target::Instance { instance_id: done.instance.id.clone() })
        .group(format!("setup-in:{}", done.instance.id));
    notifications::push(app, notification, false);
}

// ── Commands ──

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WithView {
    code: String,
    following: Option<bool>,
    up_to_date: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedView {
    instance_id: String,
    with: Vec<WithView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowingView {
    from: String,
    id: String,
    name: String,
    /// Ours, once taken.
    instance_id: Option<String>,
    /// "Fabric · 26.3"
    label: String,
    modpack: Option<String>,
    files: usize,
    own: Vec<String>,
    at: i64,
    /// Mods and packs that changed since (0 when up to date).
    changes: usize,
    /// Something changed, if only the version.
    behind: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupsView {
    shared: Vec<SharedView>,
    following: Vec<FollowingView>,
}

fn view(app: &AppHandle) -> SetupsView {
    app.state::<SetupsState>().read(|data| SetupsView {
        shared: data
            .shared
            .iter()
            .map(|shared| SharedView {
                instance_id: shared.instance_id.clone(),
                with: shared.with.iter().map(|with| WithView { code: with.code.clone(), following: with.following, up_to_date: with.has >= shared.rev }).collect(),
            })
            .collect(),
        following: data
            .whole()
            .map(|one| FollowingView {
                from: one.from.clone(),
                id: one.setup.id.clone(),
                name: one.setup.name.clone(),
                instance_id: one.instance_id.clone(),
                label: format!("{} {}", one.setup.loader.display_name(), one.setup.game_version),
                modpack: one.setup.modpack.as_ref().map(|pack| pack.title.clone()).filter(|title| !title.is_empty()),
                files: one.setup.files.len(),
                own: one.setup.own.clone(),
                at: one.at,
                changes: if one.applied < one.setup.rev { one.changes() } else { 0 },
                behind: one.instance_id.is_some() && one.applied < one.setup.rev,
            })
            .collect(),
    })
}

#[tauri::command]
pub async fn get_setups(app: AppHandle) -> Result<SetupsView, String> {
    Ok(view(&app))
}

/// Shares an instance with exactly these friends (none: stops sharing it).
#[tauri::command]
pub async fn share_setup(instance_id: String, codes: Vec<String>, app: AppHandle) -> Result<SetupsView, String> {
    if !social::is_on(&app) {
        return Err("Turn Friends on first.".into());
    }
    let (instance, _) = instance_and_dir(&app.state::<Paths>(), &instance_id)?;
    let state = app.state::<SetupsState>();
    if state.read(|data| data.followed_by(&instance_id).is_some()) {
        return Err("It follows a friend's setup already, so there's nothing of its own to share.".into());
    }
    let codes: Vec<String> = codes.into_iter().filter(|code| social::is_friend(&app, code)).collect();
    let (id, dropped) = state.change(|data| {
        let at = data.shared.iter().position(|shared| shared.instance_id == instance_id).unwrap_or_else(|| {
            data.shared.push(Shared { id: wisp_core::journal::new_id(now_ms()), instance_id: instance_id.clone(), rev: 0, fingerprint: String::new(), with: Vec::new() });
            data.shared.len() - 1
        });
        let shared = &mut data.shared[at];
        let dropped: Vec<String> = shared.with.iter().map(|with| with.code.clone()).filter(|code| !codes.contains(code)).collect();
        shared.with.retain(|with| codes.contains(&with.code));
        for code in &codes {
            match shared.with.iter_mut().find(|with| with.code == *code) {
                // Turned down before: offered again.
                Some(with) if with.following == Some(false) => *with = With { code: code.clone(), has: 0, sent_at: 0, following: None },
                Some(_) => {}
                None => shared.with.push(With { code: code.clone(), has: 0, sent_at: 0, following: None }),
            }
        }
        let id = shared.id.clone();
        data.shared.retain(|shared| !shared.with.is_empty());
        (id, dropped)
    });
    for code in dropped {
        let _ = social::send(&app, &code, &Message::SetupEnded { id: id.clone() }).await;
    }
    let shared = state.read(|data| data.shared.iter().find(|shared| shared.id == id).cloned());
    if let Some(shared) = shared {
        let _looking = state.looking.lock().await;
        send_changes(&app, &instance, shared).await?;
    }
    changed(&app);
    Ok(view(&app))
}

/// Turns a friend's setup down, or stops following it (the instance stays).
#[tauri::command]
pub async fn leave_setup(from: String, id: String, app: AppHandle) -> Result<SetupsView, String> {
    let left = app.state::<SetupsState>().change(|data| data.ended(&from, &id));
    if let Some(one) = left {
        notifications::settle(&app, |action| matches!(action, Action::GetSetup { code, setup_id } if *code == from && *setup_id == id));
        let _ = social::send(&app, &from, &Message::SetupHave { id, rev: one.applied, following: Some(false) }).await;
    }
    changed(&app);
    Ok(view(&app))
}

/// Brings a friend's changes in now instead of at the next Play.
#[tauri::command]
pub async fn bring_setup(instance_id: String, app: AppHandle, launches: State<'_, Launches>) -> Result<SetupsView, String> {
    not_running(&launches, &instance_id)?;
    crate::instance_page::awake(&app, &instance_id).await?;
    if let Some(done) = bring_in(&app, &instance_id, &Default::default()).await? {
        tell(&app, &done);
    }
    Ok(view(&app))
}

/// Makes an instance that follows a friend's setup, in the background; progress goes out on the
/// install event under the job id this returns.
#[tauri::command]
pub async fn take_setup(from: String, id: String, app: AppHandle, installs: State<'_, Installs>) -> Result<String, String> {
    let one = app.state::<SetupsState>().read(|data| data.whole().find(|one| one.from == from && one.setup.id == id).cloned()).ok_or("They don't share that any more.")?;
    if let Some(instance) = one.instance_id.as_ref().and_then(|id| app.state::<Paths>().instances().get(id)) {
        return Err(format!("You have it already: {}.", instance.name));
    }
    let (job, title) = (format!("setup:{from}:{id}"), one.setup.name.clone());
    {
        let mut active = installs.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if active.contains_key(&job) {
            return Err(format!("{title} is on its way already."));
        }
        active.insert(job.clone(), InstallEvent { job_id: job.clone(), title: title.clone(), update: InstallUpdate::Preparing });
    }
    let running = job.clone();
    tauri::async_runtime::spawn(async move {
        let report = |update: InstallUpdate| {
            let event = InstallEvent { job_id: running.clone(), title: title.clone(), update };
            if let Some(installs) = app.try_state::<Installs>() {
                let mut active = installs.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if matches!(event.update, InstallUpdate::Done { .. } | InstallUpdate::Failed { .. }) {
                    active.remove(&running);
                } else {
                    active.insert(running.clone(), event.clone());
                }
            }
            let _ = app.emit(INSTALL_EVENT, event);
        };
        match make(&app, &one, &report).await {
            Ok(done) => {
                let _ = social::send(&app, &one.from, &Message::SetupHave { id: one.setup.id.clone(), rev: one.setup.rev, following: Some(true) }).await;
                notifications::settle(&app, |action| matches!(action, Action::GetSetup { code, setup_id } if *code == one.from && *setup_id == one.setup.id));
                report(InstallUpdate::Done { instance_id: done.instance.id, skipped: done.brought.lost });
            }
            Err(message) => report(InstallUpdate::Failed { message }),
        }
    });
    Ok(job)
}

async fn make(app: &AppHandle, one: &Following, report: &(dyn Fn(InstallUpdate) + Send + Sync)) -> Result<InPlace, String> {
    let (paths, network) = (app.state::<Paths>(), app.state::<Network>());
    let settings = current_settings(&app.state::<SettingsState>());
    let instances = paths.instances();
    let setup = &one.setup;
    report(InstallUpdate::Preparing);
    // The modpack first, for its configs; when Modrinth doesn't have that version any more, the
    // mods alone still make the same setup.
    let from_pack = match &setup.modpack {
        Some(pack) => {
            let cache = paths.data.join("cache").join("modpacks");
            let request = modpack::Request { project_id: &pack.project_id, version_id: Some(&pack.version_id), cache_dir: &cache, concurrency: settings.concurrent_downloads as usize, now_ms: now_ms(), curseforge_key: None };
            modpack::install(&network.downloads, &instances, request, report).await.ok().map(|installed| installed.instance)
        }
        None => None,
    };
    let made = match from_pack {
        Some(instance) => instances.update(&instance.id, |stored| stored.name = setup.name.clone()),
        None => instances.create(
            NewInstance { name: setup.name.clone(), game_version: setup.game_version.clone(), loader: setup.loader, loader_version: setup.loader_version.clone(), icon: None },
            setup.loader_version.clone(),
            now_ms(),
        ),
    }
    .map_err(|error| error.to_string())?;
    crate::seed_options(&instances, &settings, &made.id);
    let counter = Arc::new(Progress::default());
    let putting = put_in(app, made.clone(), one, true, &counter);
    tokio::pin!(putting);
    let mut tick = tokio::time::interval(Duration::from_millis(200));
    let done = loop {
        tokio::select! {
            done = &mut putting => break done,
            _ = tick.tick() => {
                use std::sync::atomic::Ordering::Relaxed;
                if counter.total_files.load(Relaxed) > 0 {
                    report(InstallUpdate::Downloading { done_bytes: counter.done_bytes.load(Relaxed), total_bytes: counter.total_bytes.load(Relaxed), done_files: counter.done_files.load(Relaxed), total_files: counter.total_files.load(Relaxed) });
                }
            }
        }
    };
    if done.is_err() && !busy(&app.state::<Launches>(), &made.id) {
        // Half an instance is no use to anyone; this one was made a moment ago.
        let _ = instances.delete(&made.id);
    }
    done
}
