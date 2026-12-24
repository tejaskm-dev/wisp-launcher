//! The chat of servers hosted here: read off the server's own output, written through its
//! console, and passed on to the friends who may follow it from their own Wisp.
//!
//! Friends ask over the friends channel, whose messages are signed, so the host's Wisp knows which
//! friend asks. Which player that friend is comes from the server itself, as they log in over
//! their own link (`link_of`, `heard`), or from the role the host gave them: never from what they
//! say they're called.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex as SyncMutex};
use std::time::Duration;

use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use wisp_core::hosting::content;
use wisp_core::hosting::players::{self, List};
use wisp_core::hosting::process::ConsoleLine;
use wisp_core::hosting::properties::Properties;
use wisp_core::hosting::HostedServer;
use wisp_core::netlog::Level;
use wisp_core::server_chat::batch::{self, Watchers};
use wisp_core::server_chat::lines::{Heard, ServerEar};
use wisp_core::server_chat::rules::{self, Pace, Proofs, Refusal, Standing};
use wisp_core::server_chat::{ChatLine, Kept, Place, mutes, say};
use wisp_core::social::Message;
use wisp_core::tunnel::Service;

use super::{GONE, RunState, lock, netlog, process_of, state_name, store};
use crate::server_chat::{self as shared, chats};
use crate::{Paths, now_ms, social};

/// How many connections of one friend's can be waiting to log in.
const PLAYS_EACH: usize = 8;
/// How long a friend turned away for not having joined yet is remembered, to answer them once they
/// have.
const WAITING_KEPT_MS: i64 = 30 * 60 * 1000;
/// How often a plugin server's log file is read.
const READ_EVERY: Duration = Duration::from_millis(600);
/// The most of the log read at once.
const READ_AT_ONCE: u64 = 512 * 1024;

/// A friend who asked before the server knew them.
struct Waiting {
    after: Option<String>,
    open: bool,
    at: i64,
}

/// One run of a server, as its chat sees it.
struct Run {
    ear: SyncMutex<ServerEar>,
    /// Plugins can reword chat in ways the console doesn't tell from a plugin's own lines; the log
    /// file does. Those servers are read from it.
    from_file: AtomicBool,
    watchers: SyncMutex<Watchers>,
    /// Whose link is whose: a certificate's fingerprint → the friend it was let in for.
    links: SyncMutex<HashMap<String, String>>,
    /// Friends' games on their way in: the port the server sees each come from, for as long as the
    /// connection is open.
    plays: SyncMutex<Vec<(u16, String)>>,
    /// Friends who play under a name that's someone else's here.
    clashes: SyncMutex<HashMap<String, String>>,
    waiting: SyncMutex<HashMap<String, Waiting>>,
    /// Numbers friends say in the game to show which phone player they are.
    proofs: SyncMutex<Proofs>,
    wake: tokio::sync::Notify,
    tasks: SyncMutex<Vec<JoinHandle<()>>>,
}

static RUNS: LazyLock<SyncMutex<HashMap<String, Arc<Run>>>> = LazyLock::new(Default::default);
/// How fast each friend may ask for a server's chat, running or not: (friend, server) → pace.
static ASKS: LazyLock<SyncMutex<HashMap<(String, String), Pace>>> = LazyLock::new(Default::default);
/// How fast each friend may write, whether it gets said or not, and how often they're told to slow
/// down.
static SAYS: LazyLock<SyncMutex<HashMap<String, (Pace, Pace)>>> = LazyLock::new(Default::default);
/// What's being said right now: (friend, their id for it).
static BEING_SAID: LazyLock<SyncMutex<HashSet<(String, String)>>> = LazyLock::new(Default::default);

fn run_of(id: &str) -> Option<Arc<Run>> {
    lock(&RUNS).get(id).cloned()
}

fn key(id: &str) -> String {
    Place::Own(id.to_string()).key()
}

// ── A run, from start to end ──

/// A server is about to start: whoever comes in over a friend's link is noted from the first.
pub(super) fn starting(app: &AppHandle, server: &HostedServer, dir: &std::path::Path, service: &Service) {
    let plugins = server.software.is_some().then(|| content::list(server, dir).into_iter().filter(|item| item.enabled).map(|item| item.name).collect::<Vec<_>>());
    let run = Arc::new(Run {
        from_file: AtomicBool::new(plugins.is_some()),
        ear: SyncMutex::new(ServerEar::new(plugins)),
        watchers: SyncMutex::default(),
        links: SyncMutex::default(),
        plays: SyncMutex::default(),
        clashes: SyncMutex::default(),
        waiting: SyncMutex::default(),
        proofs: SyncMutex::default(),
        wake: tokio::sync::Notify::new(),
        tasks: SyncMutex::default(),
    });
    {
        let run = Arc::downgrade(&run);
        *service.on_play.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(move |peer: &str, from: SocketAddr, open: bool| {
            let Some(run) = run.upgrade() else {
                return;
            };
            let friend = lock(&run.links).get(&peer.to_ascii_lowercase()).cloned();
            let mut plays = lock(&run.plays);
            plays.retain(|(port, _)| *port != from.port());
            if let Some(friend) = friend.filter(|friend| open && plays.iter().filter(|(_, other)| other == friend).count() < PLAYS_EACH) {
                plays.push((from.port(), friend));
            }
        }));
    }
    let sending = {
        let (app, id, run) = (app.clone(), server.id.clone(), run.clone());
        tauri::async_runtime::spawn(async move { pass_on(app, id, run).await })
    };
    let rules = {
        let (app, id, run, dir) = (app.clone(), server.id.clone(), run.clone(), dir.to_path_buf());
        tauri::async_runtime::spawn(async move { watch_rules(app, id, run, dir).await })
    };
    lock(&run.tasks).extend([sending, rules]);
    if let Some(old) = lock(&RUNS).insert(server.id.clone(), run) {
        old.end();
    }
    shared::list_changed(app);
}

impl Run {
    fn end(&self) {
        for task in lock(&self.tasks).drain(..) {
            task.abort();
        }
    }
}

/// It's up: a plugin server's log is this run's by now, and is followed.
pub(super) fn up(app: &AppHandle, id: &str) {
    shared::list_changed(app);
    let Some(run) = run_of(id).filter(|run| run.from_file.load(Ordering::Relaxed)) else {
        return;
    };
    let Some(dir) = store(&app.state::<Paths>()).dir_of(id) else {
        return;
    };
    let reading = {
        let (app, id, run) = (app.clone(), id.to_string(), run.clone());
        tauri::async_runtime::spawn(async move { follow_log(app, id, run, dir.join("logs").join("latest.log")).await })
    };
    lock(&run.tasks).push(reading);
}

/// It stopped.
pub(super) fn ended(app: &AppHandle, id: &str) {
    if let Some(run) = lock(&RUNS).remove(id) {
        run.end();
    }
    shared::list_changed(app);
}

/// The server was deleted.
pub(super) fn deleted(app: &AppHandle, id: &str) {
    chats(app, |chats| chats.forget(&key(id)));
    shared::list_changed(app);
}

/// A friend was let in, and this is the certificate their link shows. The first one it was let in
/// for keeps it.
pub(super) fn link_of(id: &str, fingerprint: &str, friend: &str) {
    if let Some(run) = run_of(id) {
        lock(&run.links).entry(fingerprint.to_ascii_lowercase()).or_insert_with(|| friend.to_string());
    }
}

/// Lines from the server's console.
pub(super) fn console(app: &AppHandle, id: &str, lines: &[ConsoleLine]) {
    let Some(run) = run_of(id).filter(|run| !run.from_file.load(Ordering::Relaxed)) else {
        return;
    };
    // What the server printed, not what was typed or what Wisp noted.
    for line in lines.iter().filter(|line| matches!(line.level, "info" | "warn" | "error")) {
        heard(app, id, &run, &line.text, line.at);
    }
}

/// Reads a log file as it grows, across the new one the server starts at midnight.
async fn follow_log(app: AppHandle, id: String, run: Arc<Run>, path: PathBuf) {
    let mut tries = 0;
    let mut file = loop {
        match tokio::fs::File::open(&path).await {
            Ok(file) => break file,
            Err(_) if tries < 10 => {
                tries += 1;
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            // No log file: the console says most of it too.
            Err(_) => {
                run.from_file.store(false, Ordering::Relaxed);
                return;
            }
        }
    };
    let mut at = 0u64;
    let mut rest = Vec::new();
    loop {
        let mut bytes = Vec::new();
        let read = (&mut file).take(READ_AT_ONCE).read_to_end(&mut bytes).await.unwrap_or(0) as u64;
        at += read;
        rest.extend_from_slice(&bytes);
        while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = rest.drain(..=end).collect();
            heard(&app, &id, &run, String::from_utf8_lossy(&line).trim_end(), now_ms());
        }
        // A line without an end isn't one of the server's.
        if rest.len() as u64 > READ_AT_ONCE {
            rest.clear();
        }
        if read == READ_AT_ONCE {
            continue;
        }
        tokio::time::sleep(READ_EVERY).await;
        // Shorter than what was read: a new file took its place. The rest of the old one is read
        // first.
        if tokio::fs::metadata(&path).await.is_ok_and(|now| now.len() < at) {
            let mut last = Vec::new();
            let _ = file.read_to_end(&mut last).await;
            rest.extend_from_slice(&last);
            for line in rest.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()) {
                heard(&app, &id, &run, String::from_utf8_lossy(line).trim_end(), now_ms());
            }
            rest.clear();
            if let Ok(mut new) = tokio::fs::File::open(&path).await {
                let _ = new.rewind().await;
                file = new;
                at = 0;
            }
        }
    }
}

fn heard(app: &AppHandle, id: &str, run: &Arc<Run>, line: &str, at: i64) {
    let Some(said) = lock(&run.ear).hear(line) else {
        return;
    };
    match said {
        Heard::Chat(spoken) => {
            // A friend on a phone showing who they are: that was for us, not for the chat.
            let shown = lock(&run.proofs).heard(&spoken.player, &spoken.text, at).filter(|friend| social::is_friend(app, friend));
            if let Some(friend) = shown {
                netlog(app, Some(id), Level::Info, "chat", &format!("{} is {} here: they said their number in the chat.", social::friend_name(app, &friend), spoken.player));
                known(app, id, run, &friend, &spoken.player);
                return;
            }
            let line = ChatLine { id: wisp_core::journal::new_id(at), player: spoken.player, text: spoken.text, at, action: spoken.action, wisp: false, sent_as: None };
            let mine = shared::is_mine(app, &line.player);
            keep(app, id, line, mine);
        }
        Heard::LoggedIn { name, from } => {
            let friend = from.filter(|from| from.ip().is_loopback()).and_then(|from| {
                // For this login only: the port may be someone else's next.
                let mut plays = lock(&run.plays);
                plays.iter().position(|(port, ..)| *port == from.port()).map(|at| plays.remove(at).1)
            });
            if let Some(friend) = friend {
                known(app, id, run, &friend, &name);
            }
        }
        Heard::Left { .. } => {}
    }
}

/// Keeps a line said on a server of ours, and wakes whoever passes it on.
fn keep(app: &AppHandle, id: &str, line: ChatLine, mine: bool) {
    let name = store(&app.state::<Paths>()).get(id).map(|server| server.name).unwrap_or_default();
    shared::heard(app, &Place::Own(id.to_string()), &name, vec![Kept { line, mine, delivery: None, problem: None }]);
    if let Some(run) = run_of(id) {
        run.wake.notify_one();
    }
}

/// Names that can't be this friend's on a server: our own, and those a role ties to someone else.
/// Where Mojang didn't check the name, nobody just becomes an operator or someone with a role
/// either: the host can say who they are with a role of their own.
fn taken(app: &AppHandle, server: &HostedServer, friend: &str, checked: bool) -> Vec<String> {
    let mut taken = shared::my_names(app);
    if !checked {
        let tied = |name: &str| server.roles.members.iter().any(|member| member.friend.as_deref() == Some(friend) && member.name.eq_ignore_ascii_case(name));
        let ops = players::read(&store(&app.state::<Paths>()).root().join(&server.id), List::Ops).into_iter().map(|entry| entry.name);
        let roles = server.roles.members.iter().filter(|member| member.friend.is_none()).map(|member| member.name.clone());
        taken.extend(ops.chain(roles).filter(|name| !tied(name)));
    }
    taken.extend(server.roles.members.iter().filter(|member| member.friend.as_deref().is_some_and(|other| other != friend)).map(|member| member.name.clone()));
    taken
}

/// The server let `player` in from a friend's own link: that's who the friend is here.
fn known(app: &AppHandle, id: &str, run: &Arc<Run>, friend: &str, player: &str) {
    let Some(server) = store(&app.state::<Paths>()).get(id) else {
        return;
    };
    let online_mode = Properties::read(&store(&app.state::<Paths>()).root().join(id)).get("online-mode").is_none_or(|value| value.trim() == "true");
    // Signing in through Wisp's skin server doesn't prove a name, only Mojang does.
    let checked = online_mode && !super::signs_in_through_wisp();
    let taken = taken(app, &server, friend, checked);
    let is_theirs = chats(app, |chats| chats.edit(&key(id), |entry| entry.players.saw(friend, player, checked, &taken, now_ms())));
    if is_theirs {
        lock(&run.clashes).remove(friend);
    } else {
        lock(&run.clashes).insert(friend.to_string(), player.to_string());
        netlog(app, Some(id), Level::Warn, "chat", &format!("{} plays as {player}, a name that's someone else's here, so they can't write as {player} from their Wisp.", social::friend_name(app, friend)));
        return;
    }
    // They asked for the chat before they were known: now they get it.
    if let Some(waiting) = lock(&run.waiting).remove(friend).filter(|waiting| now_ms() - waiting.at < WAITING_KEPT_MS) {
        let (app, id, friend) = (app.clone(), id.to_string(), friend.to_string());
        tauri::async_runtime::spawn(async move { follow(&app, &friend, &id, waiting.after, waiting.open).await });
    }
}

// ── What the list shows ──

pub struct Look {
    pub name: String,
    pub state: &'static str,
    pub players: Vec<String>,
    pub max_players: u32,
}

/// The servers hosted here, running ones first.
pub fn ids(app: &AppHandle) -> Vec<String> {
    let mut servers = store(&app.state::<Paths>()).list();
    servers.sort_by_key(|server| (process_of(app, &server.id).is_none(), std::cmp::Reverse(server.last_started.unwrap_or(server.created))));
    servers.into_iter().map(|server| server.id).collect()
}

pub fn look(app: &AppHandle, id: &str) -> Option<Look> {
    let store = store(&app.state::<Paths>());
    let server = store.get(id)?;
    let properties = Properties::read(&store.root().join(id));
    let hosting = app.state::<super::Hosting>();
    let live = lock(&hosting.live);
    let current = live.get(id);
    Some(Look {
        name: server.name,
        state: match state_name(current, None) {
            "running" => "running",
            "preparing" | "starting" => "starting",
            _ => "stopped",
        },
        players: current.and_then(|live| live.process.as_ref()).map(|process| process.players()).unwrap_or_default(),
        max_players: properties.get("max-players").and_then(|value| value.trim().parse().ok()).unwrap_or(20),
    })
}

// ── Speaking ──

/// Says something on a server of ours, as us.
pub async fn say_as_host(app: &AppHandle, id: &str, text: &str) -> Result<(), String> {
    let player = shared::my_name(app).ok_or("Add a Minecraft account first, so your messages have a name.")?;
    let line = put_in(app, id, &player, text, None).await?;
    keep(app, id, line, true);
    Ok(())
}

/// Puts a message into the server's chat, and gives it back as the line it became.
async fn put_in(app: &AppHandle, id: &str, player: &str, text: &str, sent_as: Option<String>) -> Result<ChatLine, String> {
    let text = say::clean(text);
    let command = say::command(player, &text).ok_or("That message can't be sent.")?;
    let process = process_of(app, id).filter(|process| process.state() == RunState::Running).ok_or("The server isn't running right now.")?;
    process.send_as(&command, &format!("<{player}> {text}")).await.map_err(|error| format!("The server didn't take it: {error}"))?;
    let at = now_ms();
    Ok(ChatLine { id: wisp_core::journal::new_id(at), player: player.to_string(), text, at, action: false, wisp: true, sent_as })
}

// ── Friends ──

/// Everything the rules need to know about a friend on a server.
fn standing(app: &AppHandle, friend: &str, server: &HostedServer) -> Standing {
    let dir = store(&app.state::<Paths>()).root().join(&server.id);
    let role = server.roles.members.iter().find(|member| member.friend.as_deref() == Some(friend));
    let entry = chats(app, |chats| chats.entry(&key(&server.id)).cloned()).unwrap_or_default();
    // The host tied them to a player by hand: that's who they are.
    let bound = entry.players.bound(friend);
    let taken = taken(app, server, friend, bound.is_some_and(|bound| bound.checked));
    let player = role.map(|member| member.name.clone()).or_else(|| entry.players.of(friend).map(str::to_string)).filter(|player| !taken.iter().any(|name| name.eq_ignore_ascii_case(player)));
    let named = |list: List| player.as_deref().and_then(|player| players::read(&dir, list).into_iter().find(|entry| entry.name.eq_ignore_ascii_case(player)));
    let (whitelisted, op) = (named(List::Whitelist), named(List::Ops));
    let uuid = whitelisted.as_ref().or(op.as_ref()).map(|entry| entry.uuid.clone());
    Standing {
        shared: is_shared(server, &entry),
        invited: server.friends_join || server.invited.iter().any(|code| code == friend) || role.is_some(),
        running: process_of(app, &server.id).is_some_and(|process| process.state() == RunState::Running),
        banned: player.as_deref().is_some_and(|player| players::is_banned(&dir, player, now_ms())),
        clash: run_of(&server.id).and_then(|run| lock(&run.clashes).get(friend).cloned()),
        whitelist_on: Properties::read(&dir).get("white-list").is_some_and(|value| value.trim() == "true"),
        whitelisted: whitelisted.is_some() || op.is_some(),
        silenced: player.as_deref().is_some_and(|player| entry.silenced.iter().any(|silenced| silenced.eq_ignore_ascii_case(player))) || entry.silenced_friends.iter().any(|(code, _)| code == friend),
        mute: player.as_deref().map(|player| mutes::read(&dir, player, uuid.as_deref(), now_ms())).unwrap_or_default(),
        player,
    }
}

/// Whether friends may follow a server's chat: what the host chose. Until then yes, except with
/// plugins, whose staff and private channels can look just like public chat.
pub fn is_shared(server: &HostedServer, entry: &wisp_core::server_chat::store::Entry) -> bool {
    entry.shared.unwrap_or(server.software.is_none())
}

pub fn shared_now(app: &AppHandle, id: &str) -> Option<bool> {
    let server = store(&app.state::<Paths>()).get(id)?;
    let entry = chats(app, |chats| chats.entry(&key(id)).cloned()).unwrap_or_default();
    Some(is_shared(&server, &entry))
}

/// The friend a player is on a server, for keeping them silent under any name.
pub fn friend_playing(app: &AppHandle, id: &str, player: &str) -> Option<String> {
    let role = store(&app.state::<Paths>()).get(id).and_then(|server| server.roles.members.into_iter().find(|member| member.name.eq_ignore_ascii_case(player)).and_then(|member| member.friend));
    role.or_else(|| chats(app, |chats| chats.entry(&key(id)).and_then(|entry| entry.players.0.iter().find(|bound| bound.player.eq_ignore_ascii_case(player)).map(|bound| bound.friend.clone()))))
}

/// From when on a friend may have a server's lines: since it's shared, and since they first came
/// (someone with a role was let in by hand, and has them all).
fn since_for(app: &AppHandle, server: &HostedServer, friend: &str) -> i64 {
    let role = server.roles.members.iter().any(|member| member.friend.as_deref() == Some(friend));
    chats(app, |chats| chats.entry(&key(&server.id)).map_or(0, |entry| entry.shared_since.max(entry.players.bound(friend).filter(|_| !role).map_or(0, |bound| bound.at))))
}

/// A server's lines, as they travel.
fn lines_of(app: &AppHandle, id: &str) -> Vec<ChatLine> {
    chats(app, |chats| chats.lines(&key(id)).iter().filter(|kept| kept.delivery.is_none()).map(|kept| kept.line.clone()).collect())
}

/// Lines as one friend gets them: only their own carry the id their Wisp gave them, so nobody can
/// learn another's and have a line of theirs taken for it.
fn for_friend(lines: Vec<ChatLine>, player: &str) -> Vec<ChatLine> {
    lines.into_iter().map(|line| if line.player.eq_ignore_ascii_case(player) { line } else { ChatLine { sent_as: None, ..line } }).collect()
}

/// A friend asks to follow a server's chat.
pub async fn watched(app: AppHandle, from: String, server_id: String, after: Option<String>, open: bool) {
    // Appearing offline means to friends' Wisps too.
    if social::is_invisible(&app) {
        return;
    }
    // Made-up servers all count as one.
    let counted = store(&app.state::<Paths>()).get(&server_id).map(|_| server_id.clone()).unwrap_or_default();
    if !lock(&ASKS).entry((from.clone(), counted)).or_default().take(now_ms()) {
        return;
    }
    follow(&app, &from, &server_id, after, open).await;
}

async fn follow(app: &AppHandle, friend: &str, server_id: &str, after: Option<String>, open: bool) {
    let answer = |lines: Vec<ChatLine>, player: Option<String>, refused: Option<String>, quiet: Option<String>, proof: Option<String>| Message::ServerChatLines { server_id: server_id.to_string(), lines, player, refused, quiet, proof };
    let Some(server) = store(&app.state::<Paths>()).get(server_id) else {
        let _ = social::send(app, friend, &answer(Vec::new(), None, Some("That server isn't there anymore.".into()), None, None)).await;
        return;
    };
    let standing = standing(app, friend, &server);
    let run = run_of(server_id);
    let player = match rules::may_read(&standing) {
        Ok(player) => player,
        Err(refusal) => {
            // Who joins from a phone comes in by its address, not over a friend's link.
            let proof = run.as_ref().filter(|_| refusal == Refusal::NotSeenYet && server.phones.is_some()).map(|run| lock(&run.proofs).ask(friend, now_ms()));
            if let Some(run) = &run {
                lock(&run.watchers).stop(friend);
                if standing.player.is_none() {
                    lock(&run.waiting).insert(friend.to_string(), Waiting { after, open, at: now_ms() });
                }
            }
            let _ = social::send(app, friend, &answer(Vec::new(), None, Some(refusal.to_string()), None, proof)).await;
            return;
        }
    };
    let quiet = rules::may_speak(&standing).err().map(|refusal| refusal.to_string());
    let from = since_for(app, &server, friend);
    let mut lines = batch::since(&lines_of(app, server_id), after.as_deref());
    lines.retain(|line| line.at >= from);
    let lines = for_friend(lines, &player);
    let last = lines.last().map(|line| line.id.clone()).or(after);
    if let Some(run) = &run {
        lock(&run.watchers).watch(friend, last, open, now_ms());
        run.wake.notify_one();
    }
    if social::send(app, friend, &answer(lines, Some(player), None, quiet, None)).await.is_err()
        && let Some(run) = &run
    {
        // It didn't leave: they ask again with where they really are.
        lock(&run.watchers).stop(friend);
    }
}

/// Tells the friends following when a ban, a pardon or the whitelist changes what they may do,
/// however it was changed: from Wisp, the console or in the game. The server keeps all of it in
/// these files.
async fn watch_rules(app: AppHandle, id: String, run: Arc<Run>, dir: PathBuf) {
    let written = || ["banned-players.json", "banned-ips.json", "whitelist.json", "server.properties"].map(|file| std::fs::metadata(dir.join(file)).and_then(|meta| meta.modified()).ok());
    let mut before = written();
    // Friends who followed until a change shut them out: the next one may let them back in.
    let mut shut_out: Vec<(String, Option<String>, bool, i64)> = Vec::new();
    loop {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let now = written();
        if now == before {
            continue;
        }
        before = now;
        let mut asking = std::mem::take(&mut shut_out);
        asking.retain(|(.., since)| now_ms() - since < WAITING_KEPT_MS);
        for watcher in &lock(&run.watchers).0 {
            asking.retain(|(friend, ..)| *friend != watcher.friend);
            asking.push((watcher.friend.clone(), watcher.after.clone(), watcher.open, now_ms()));
        }
        for (friend, after, open, since) in asking {
            if social::is_invisible(&app) || !social::is_friend(&app, &friend) {
                continue;
            }
            follow(&app, &friend, &id, after.clone(), open).await;
            if !lock(&run.watchers).0.iter().any(|watcher| watcher.friend == friend) {
                shut_out.push((friend, after, open, since));
            }
        }
    }
}

/// Passes new lines on to the friends following, each as often as they need them.
async fn pass_on(app: AppHandle, id: String, run: Arc<Run>) {
    loop {
        let watched = !lock(&run.watchers).0.is_empty();
        let mut next = None;
        if watched {
            let lines = lines_of(&app, &id);
            let due = lock(&run.watchers).due(&lines, now_ms());
            if !due.is_empty() {
                // Rules can change between two batches: a ban, a whitelist, a friend removed.
                let server = store(&app.state::<Paths>()).get(&id);
                let hidden = social::is_invisible(&app);
                for (friend, lines) in due {
                    let Some(server) = server.as_ref().filter(|_| !hidden && social::is_friend(&app, &friend)) else {
                        lock(&run.watchers).stop(&friend);
                        continue;
                    };
                    let standing = standing(&app, &friend, server);
                    let from = since_for(&app, server, &friend);
                    let mut lines = lines;
                    lines.retain(|line| line.at >= from);
                    let message = match rules::may_read(&standing) {
                        Ok(player) => {
                            let quiet = rules::may_speak(&standing).err().map(|refusal| refusal.to_string());
                            Message::ServerChatLines { server_id: id.clone(), lines: for_friend(lines, &player), player: Some(player), refused: None, quiet, proof: None }
                        }
                        Err(refusal) => {
                            lock(&run.watchers).stop(&friend);
                            Message::ServerChatLines { server_id: id.clone(), lines: Vec::new(), player: None, refused: Some(refusal.to_string()), quiet: None, proof: None }
                        }
                    };
                    let (app, run) = (app.clone(), run.clone());
                    tauri::async_runtime::spawn(async move {
                        if social::send(&app, &friend, &message).await.is_err() {
                            lock(&run.watchers).stop(&friend);
                        }
                    });
                }
            }
            next = lock(&run.watchers).next(&lines, now_ms());
        }
        let wait = next.map_or(Duration::from_secs(60), |at| Duration::from_millis((at - now_ms()).clamp(50, 60_000) as u64));
        tokio::select! {
            _ = run.wake.notified() => {}
            _ = tokio::time::sleep(wait) => {}
        }
    }
}

/// A friend wants something said on a server.
pub async fn saying(app: AppHandle, from: String, server_id: String, id: String, text: String) {
    // Appearing offline means to friends' Wisps too: no answer, as when Wisp is closed.
    if social::is_invisible(&app) {
        return;
    }
    // Before anything is looked up: refused messages cost as much as others.
    let (may, tell) = {
        let mut says = lock(&SAYS);
        let (pace, told) = says.entry(from.clone()).or_default();
        let may = pace.take(now_ms());
        (may, !may && told.take(now_ms()))
    };
    let said = if may {
        // A copy of one that's just being said: the first one's answer is for both.
        let one = (from.clone(), id.clone());
        if !lock(&BEING_SAID).insert(one.clone()) {
            return;
        }
        let said = say_for(&app, &from, &server_id, &id, &text).await;
        lock(&BEING_SAID).remove(&one);
        said
    } else if tell {
        Err("You're writing very fast. Wait a few seconds, then send it again.".into())
    } else {
        return;
    };
    let (line, error) = match said {
        Ok(line) => (Some(line), None),
        Err(error) => (None, Some(error)),
    };
    let _ = social::send(&app, &from, &Message::ServerChatSaid { server_id, id, line, error }).await;
}

async fn say_for(app: &AppHandle, from: &str, server_id: &str, sent_as: &str, text: &str) -> Result<ChatLine, String> {
    let server = store(&app.state::<Paths>()).get(server_id).ok_or(GONE)?;
    let standing = standing(app, from, &server);
    // Their Wisp sends it again when our answer got lost: it's said once, and it was said even if
    // they couldn't say it now.
    let already = standing.player.as_deref().and_then(|player| chats(app, |chats| chats.said(&key(server_id), player, sent_as).map(|kept| kept.line.clone())));
    if let Some(line) = already {
        return Ok(line);
    }
    let player = rules::may_speak(&standing).map_err(|refusal| refusal.to_string())?;
    let line = put_in(app, server_id, &player, text, Some(sent_as.to_string())).await?;
    keep(app, server_id, line.clone(), false);
    Ok(line)
}

/// The host changed who may follow or write: whoever's following hears at the next line, or now if
/// they may not read anymore.
pub fn rules_changed(app: &AppHandle, server_id: &str) {
    let Some(run) = run_of(server_id) else {
        return;
    };
    let following: Vec<(String, Option<String>, bool)> = lock(&run.watchers).0.iter().map(|watcher| (watcher.friend.clone(), watcher.after.clone(), watcher.open)).collect();
    for (friend, after, open) in following {
        let (app, server_id) = (app.clone(), server_id.to_string());
        tauri::async_runtime::spawn(async move { follow(&app, &friend, &server_id, after, open).await });
    }
}

/// Not a friend anymore: they follow nothing here, and are nobody's player.
pub fn friend_gone(app: &AppHandle, code: &str) {
    lock(&ASKS).retain(|(friend, _), _| friend != code);
    lock(&SAYS).remove(code);
    let runs: Vec<Arc<Run>> = lock(&RUNS).values().cloned().collect();
    for run in runs {
        lock(&run.watchers).stop(code);
        lock(&run.waiting).remove(code);
        lock(&run.proofs).forget(code);
        lock(&run.links).retain(|_, friend| friend != code);
        lock(&run.plays).retain(|(_, friend)| friend != code);
    }
    chats(app, |chats| {
        let ours: Vec<String> = chats.entries().iter().filter(|(_, entry)| entry.players.of(code).is_some()).map(|(key, _)| key.clone()).collect();
        for conversation in ours {
            chats.edit(&conversation, |entry| entry.players.forget(code));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friends_get_only_their_own_message_ids() {
        let line = |player: &str, sent_as: &str| ChatLine { id: "x".into(), player: player.into(), text: "hi".into(), at: 1, action: false, wisp: true, sent_as: Some(sent_as.into()) };
        let sent = for_friend(vec![line("Alex", "mine"), line("Bob", "theirs")], "alex");
        assert_eq!(sent[0].sent_as.as_deref(), Some("mine"));
        assert_eq!(sent[1].sent_as, None);
    }
}
