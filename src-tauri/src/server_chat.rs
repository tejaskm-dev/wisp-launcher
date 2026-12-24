//! Server chat in the Friends section: a conversation for each Minecraft server you're in, with
//! what players say there and, where it's possible, what you say back from Wisp. The rules, the
//! formats and the store live in wisp_core::server_chat.
//!
//! - Servers hosted here are read and written in hosting::chat, which also answers friends.
//! - Friends' servers: this Wisp asks the host's to pass the chat on, again every few minutes, and
//!   hands it what you write. The host decides.
//! - Other servers: read off the game's output while you play there (`listen_to_game`). Only the
//!   game itself can write there.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex as SyncMutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use wisp_core::notifications::{Category, Notification, Target};
use wisp_core::server_chat::follow::{self, Answer, Following, LOOK_EVERY, OFF_THE_GAME, SAID_WITHIN, last_from_host, shown};
pub use wisp_core::server_chat::follow::ServerMessage;
use wisp_core::server_chat::lines::{GameEar, InGame};
use wisp_core::server_chat::{ChatLine, Kept, Place, ServerChats, say, store};
use wisp_core::social::Message;

use crate::{Paths, hosting, notifications, now_ms, social};

/// Sent when the list of servers changes: one comes up, who's on, a new line (payload: null).
pub const SERVER_CHATS_EVENT: &str = "server-chats";
/// One alert per server at most this often, unless someone says your name.
const ALERT_EVERY_MS: i64 = 5 * 60 * 1000;
/// The same when they say your name.
const NAMED_EVERY_MS: i64 = 20 * 1000;
/// What was said longer ago than this is caught up on without an alert.
const NEWS_MS: i64 = 10 * 60 * 1000;
/// How exactly the time a server was last heard from is kept (every change is written to disk).
const SEEN_EVERY_MS: i64 = 60_000;
/// A game being played from this Wisp.
#[derive(Default)]
struct Game {
    /// Joined through Wisp: the game then connects to this computer, which passes it on, so its log
    /// doesn't say which server it is.
    through: Option<Place>,
    /// The server it's on.
    on: Option<Place>,
}

pub struct ServerChatState {
    chats: SyncMutex<ServerChats>,
    following: SyncMutex<HashMap<String, Following>>,
    games: SyncMutex<HashMap<String, Game>>,
    /// When each server last alerted.
    alerted: SyncMutex<HashMap<String, i64>>,
    /// Looks over friends' servers now rather than at the next turn.
    look: tokio::sync::Notify,
}

impl ServerChatState {
    pub fn new(dir: std::path::PathBuf) -> Self {
        Self {
            chats: SyncMutex::new(ServerChats::open(dir)),
            following: SyncMutex::default(),
            games: SyncMutex::default(),
            alerted: SyncMutex::default(),
            look: tokio::sync::Notify::new(),
        }
    }
}

fn lock<T>(mutex: &SyncMutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Reads or changes the store. Never call anything else of Wisp's inside.
pub(crate) fn chats<T>(app: &AppHandle, with: impl FnOnce(&mut ServerChats) -> T) -> T {
    with(&mut lock(&app.state::<ServerChatState>().chats))
}

pub(crate) fn list_changed(app: &AppHandle) {
    let _ = app.emit(SERVER_CHATS_EVENT, ());
}

fn chat_changed(app: &AppHandle, conversation: &str) {
    let _ = app.emit(social::CHAT_EVENT, conversation);
    list_changed(app);
}

/// The name we speak as: the account the game plays with.
pub(crate) fn my_name(app: &AppHandle) -> Option<String> {
    app.state::<Paths>().accounts().active().map(|account| account.name)
}

/// Every name that's ours, whichever account is in use.
pub(crate) fn my_names(app: &AppHandle) -> Vec<String> {
    app.state::<Paths>().accounts().names()
}

pub(crate) fn is_mine(app: &AppHandle, player: &str) -> bool {
    my_names(app).iter().any(|name| name.eq_ignore_ascii_case(player))
}

/// Whether we're playing on this server right now, from this Wisp.
fn playing_on(app: &AppHandle, place: &Place) -> bool {
    lock(&app.state::<ServerChatState>().games).values().any(|game| game.on.as_ref() == Some(place))
}

/// Keeps lines that arrived in a conversation, and says so: on screen, on the list, and with an
/// alert when they're news.
pub(crate) fn heard(app: &AppHandle, place: &Place, name: &str, lines: Vec<Kept>) {
    if lines.is_empty() {
        return;
    }
    let conversation = place.key();
    let seen_already = social::is_viewing(app, &conversation) || playing_on(app, place);
    let now = now_ms();
    let (news, muted) = chats(app, |chats| {
        let had = chats.lines(&conversation);
        // The first we hear of a friend's server is what was said before we came: nothing to catch
        // up on.
        let from_the_start = matches!(place, Place::Friend { .. }) && last_from_host(had).is_none();
        let news = news(had, &lines, now);
        chats.add(&conversation, lines);
        let muted = chats.edit(&conversation, |entry| {
            if !name.is_empty() {
                entry.name = name.to_string();
            }
            if (now - entry.seen).abs() > SEEN_EVERY_MS {
                entry.seen = now;
            }
            entry.hidden = false;
            entry.muted
        });
        if seen_already || from_the_start {
            chats.mark_read(&conversation);
        }
        (news.filter(|_| !from_the_start), muted)
    });
    chat_changed(app, &conversation);
    if let Some(line) = news
        && !muted
        && !seen_already
    {
        alert(app, &conversation, name, &line, now);
    }
}

/// The latest line worth an alert: someone else's, not here yet, and said just now.
fn news(had: &[Kept], arrived: &[Kept], now: i64) -> Option<ChatLine> {
    arrived.iter().rev().find(|kept| !kept.mine && now - kept.line.at < NEWS_MS && !had.iter().any(|known| known.line.id == kept.line.id)).map(|kept| kept.line.clone())
}

fn alert(app: &AppHandle, conversation: &str, server: &str, line: &ChatLine, now: i64) {
    let named = my_name(app).is_some_and(|me| store::mentions(&line.text, &me));
    {
        let state = app.state::<ServerChatState>();
        let mut alerted = lock(&state.alerted);
        let every = if named { NAMED_EVERY_MS } else { ALERT_EVERY_MS };
        if alerted.get(conversation).is_some_and(|at| now - at < every) {
            return;
        }
        alerted.insert(conversation.to_string(), now);
    }
    let body = if line.action { format!("{} {}", line.player, line.text) } else { format!("{}: {}", line.player, line.text) };
    let notification = Notification::new(format!("server-chat:{}", line.id), Category::Messages, server, now)
        .body(body)
        .target(Target::Conversation { conversation: conversation.to_string() })
        .group(format!("server-chat:{conversation}"));
    notifications::push(app, notification, false);
}

// ── Friends' servers ──

/// The friends' servers we're in: joined from this Wisp, or with a role on them.
fn friend_servers(app: &AppHandle) -> Vec<(String, String, String)> {
    let (mut found, hidden) = chats(app, |chats| {
        let mut found = Vec::new();
        let mut hidden = HashSet::new();
        for (key, entry) in chats.entries() {
            if let Some(Place::Friend { code, server_id }) = Place::parse(key) {
                if entry.hidden {
                    hidden.insert(key.clone());
                } else {
                    found.push((code, server_id, entry.name.clone()));
                }
            }
        }
        (found, hidden)
    });
    let social = app.state::<social::Social>();
    let data = social.data();
    for server in &data.moderating {
        let known = found.iter().any(|(code, id, _)| *code == server.host && *id == server.server_id);
        if !known && !hidden.contains(&Place::Friend { code: server.host.clone(), server_id: server.server_id.clone() }.key()) {
            found.push((server.host.clone(), server.server_id.clone(), server.server_name.clone()));
        }
    }
    found.retain(|(code, ..)| data.is_friend(code));
    found
}

/// Looks after friends' servers for as long as Wisp runs: asks the hosts of the ones that are up
/// to pass their chat on, and again before each ask runs out.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            look_over(&app).await;
            let state = app.state::<ServerChatState>();
            tokio::select! {
                _ = tokio::time::sleep(LOOK_EVERY) => {}
                _ = state.look.notified() => {}
            }
        }
    });
}

/// Something changed that may call for asking a host (a server came up, a conversation opened).
pub fn look_soon(app: &AppHandle) {
    if let Some(state) = app.try_state::<ServerChatState>() {
        state.look.notify_one();
    }
}

async fn look_over(app: &AppHandle) {
    if social::relays_connected(app).await == 0 {
        return;
    }
    let invisible = social::is_invisible(app);
    let mut newly_silent = false;
    for (code, server_id, _) in friend_servers(app) {
        let conversation = Place::Friend { code: code.clone(), server_id: server_id.clone() }.key();
        let now = now_ms();
        let open = social::is_viewing(app, &conversation);
        let playing = playing_on(app, &Place::Friend { code: code.clone(), server_id: server_id.clone() });
        let up = social::card_of(app, &code, &server_id).is_some_and(|card| card.online);
        let ask = {
            let state = app.state::<ServerChatState>();
            let mut following = lock(&state.following);
            let follow = following.entry(conversation.clone()).or_default();
            // Appearing offline, only what you open tells the host you're here (they know when
            // you're playing there).
            let (ask, silent) = follow.look(up, open, invisible && !playing, now);
            newly_silent |= silent;
            ask
        };
        if ask {
            let after = chats(app, |chats| last_from_host(chats.lines(&conversation)));
            let (app, message) = (app.clone(), Message::ServerChatWatch { server_id, after, open });
            tauri::async_runtime::spawn(async move {
                let _ = social::send(&app, &code, &message).await;
            });
        }
    }
    if newly_silent {
        list_changed(app);
    }
}

/// A host passed on what's said on their server (or why it won't).
pub fn arrived(app: &AppHandle, from: &str, server_id: &str, lines: Vec<ChatLine>, answer: Answer) {
    let place = Place::Friend { code: from.to_string(), server_id: server_id.to_string() };
    let conversation = place.key();
    let player = answer.player.clone();
    let changed = {
        let state = app.state::<ServerChatState>();
        let mut following = lock(&state.following);
        // Only what we asked for: a friend can't put servers on our list.
        let Some(changed) = following.get_mut(&conversation).and_then(|follow| follow.answered(answer, now_ms())) else {
            return;
        };
        changed
    };
    let name = server_name(app, from, server_id);
    chats(app, |chats| {
        for id in follow::brought_again(chats.lines(&conversation), &lines) {
            chats.delete(&conversation, &id);
        }
    });
    let kept = follow::kept(lines, player.as_deref(), now_ms());
    if kept.is_empty() {
        if changed {
            list_changed(app);
        }
        return;
    }
    heard(app, &place, &name, kept);
}

fn server_name(app: &AppHandle, code: &str, server_id: &str) -> String {
    social::card_of(app, code, server_id)
        .map(|card| card.name)
        .or_else(|| friend_servers(app).into_iter().find(|(friend, id, _)| friend == code && id == server_id).map(|(.., name)| name))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| format!("{}'s server", social::friend_name(app, code)))
}

/// The host's word on something we said.
pub fn answered(app: &AppHandle, from: &str, server_id: &str, id: &str, line: Option<ChatLine>, error: Option<String>) {
    let conversation = Place::Friend { code: from.to_string(), server_id: server_id.to_string() }.key();
    if chats(app, |chats| follow::settle(chats, &conversation, id, line, error)) {
        chat_changed(app, &conversation);
    }
}

/// Hands the host's Wisp something of ours to say, and waits for its word.
fn hand_over(app: &AppHandle, code: String, server_id: String, id: String, text: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let conversation = Place::Friend { code: code.clone(), server_id: server_id.clone() }.key();
        let message = Message::ServerChatSay { server_id, id: id.clone(), text };
        let problem = match social::send(&app, &code, &message).await {
            Ok(()) => {
                tokio::time::sleep(SAID_WITHIN).await;
                format!("{}'s Wisp didn't answer, so it may not have been said.", social::friend_name(&app, &code))
            }
            Err(error) => error,
        };
        let changed = chats(&app, |chats| follow::failed(chats, &conversation, &id, &problem));
        if changed {
            chat_changed(&app, &conversation);
        }
    });
}

/// Not friends anymore: what was kept of their servers goes, and they follow none of ours.
pub fn friend_gone(app: &AppHandle, code: &str, forget: bool) {
    if forget {
        chats(app, |chats| {
            let theirs: Vec<String> = chats.entries().keys().filter(|key| matches!(Place::parse(key), Some(Place::Friend { code: host, .. }) if host == code)).cloned().collect();
            for conversation in theirs {
                chats.forget(&conversation);
            }
        });
    }
    lock(&app.state::<ServerChatState>().following).retain(|key, _| !matches!(Place::parse(key), Some(Place::Friend { code: host, .. }) if host == code));
    hosting::chat::friend_gone(app, code);
    list_changed(app);
}

// ── The game's own output ──

/// This game is on its way to a friend's server.
pub fn joined_friend(app: &AppHandle, instance_id: &str, code: &str, server_id: &str) {
    let place = Place::Friend { code: code.to_string(), server_id: server_id.to_string() };
    let name = server_name(app, code, server_id);
    joined(app, instance_id, place, &name);
    look_soon(app);
}

/// This game is on its way to a server by its address or code.
pub fn joined_address(app: &AppHandle, instance_id: &str, key: &str, name: &str) {
    joined(app, instance_id, Place::Address(key.to_string()), name);
}

fn joined(app: &AppHandle, instance_id: &str, place: Place, name: &str) {
    list_server(app, &place, name);
    lock(&app.state::<ServerChatState>().games).entry(instance_id.to_string()).or_default().through = Some(place);
}

fn list_server(app: &AppHandle, place: &Place, name: &str) {
    let now = now_ms();
    chats(app, |chats| {
        chats.edit(&place.key(), |entry| {
            entry.name = name.to_string();
            entry.seen = now;
            entry.hidden = false;
        });
    });
    list_changed(app);
}

/// Listens to a game's output for chat, from its start.
pub fn listen_to_game(app: &AppHandle, instance_id: &str, player: &str) -> wisp_core::launch::OnLine {
    let ear = SyncMutex::new(GameEar::new(player));
    let (app, instance_id, player) = (app.clone(), instance_id.to_string(), player.to_string());
    Arc::new(move |line: &str| {
        let Some(said) = lock(&ear).hear(line) else {
            return;
        };
        match said {
            InGame::Joined { address } => {
                let place = place_of(&app, &instance_id, &address);
                // Nothing to list for one's own servers and friends': they're there already.
                if let Place::Address(key) = &place
                    && !lock(&app.state::<ServerChatState>().games).get(&instance_id).is_some_and(|game| game.through.as_ref() == Some(&place))
                {
                    list_server(&app, &place, &saved_name(&app, &instance_id, key));
                }
                lock(&app.state::<ServerChatState>().games).entry(instance_id.clone()).or_default().on = Some(place.clone());
                // You see what's said there in the game.
                chats(&app, |chats| chats.mark_read(&place.key()));
                list_changed(&app);
            }
            InGame::Left => {
                if let Some(game) = lock(&app.state::<ServerChatState>().games).get_mut(&instance_id) {
                    game.on = None;
                }
                list_changed(&app);
            }
            InGame::Chat { address, spoken } => {
                let place = place_of(&app, &instance_id, &address);
                let relayed = match &place {
                    // The server itself is right here, and heard there.
                    Place::Own(_) => true,
                    // The host's Wisp passes it on, unless it can't (an older one).
                    Place::Friend { .. } => !lock(&app.state::<ServerChatState>().following).get(&place.key()).is_some_and(|follow| follow.silent(now_ms())),
                    Place::Address(_) => false,
                };
                if relayed {
                    return;
                }
                let now = now_ms();
                let mine = spoken.player.eq_ignore_ascii_case(&player);
                let id = wisp_core::journal::new_id(now);
                let id = if matches!(place, Place::Friend { .. }) { format!("{OFF_THE_GAME}{id}") } else { id };
                let line = ChatLine { id, player: spoken.player, text: spoken.text, at: now, action: spoken.action, wisp: false, sent_as: None };
                heard(&app, &place, "", vec![Kept { line, mine, delivery: None, problem: None }]);
            }
        }
    })
}

/// The game closed.
pub fn game_over(app: &AppHandle, instance_id: &str) {
    if lock(&app.state::<ServerChatState>().games).remove(instance_id).is_some() {
        list_changed(app);
    }
}

/// Which server an address in the game's log is.
fn place_of(app: &AppHandle, instance_id: &str, address: &str) -> Place {
    if let Some(id) = hosting::hosted_here(app, address) {
        return Place::Own(id);
    }
    let local = wisp_core::servers::ServerAddress::parse(address).is_ok_and(|parsed| parsed.host == "localhost" || parsed.host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback()));
    if local && let Some(place) = lock(&app.state::<ServerChatState>().games).get(instance_id).and_then(|game| game.through.clone()) {
        return place;
    }
    // Back into a server joined through Wisp, from the game's own list: the same chat.
    match hosting::joined_through(app, instance_id, address) {
        Some(hosting::JoinWay::Friend { code, server_id }) => return Place::Friend { code, server_id },
        Some(hosting::JoinWay::Code { code }) => return Place::Address(code),
        None => {}
    }
    let key = wisp_core::servers::address_key(address).unwrap_or_else(|| address.to_ascii_lowercase());
    Place::Address(key.strip_suffix(":25565").map(str::to_string).unwrap_or(key))
}

/// What the game's own server list calls an address, else the address.
fn saved_name(app: &AppHandle, instance_id: &str, address: &str) -> String {
    let wanted = wisp_core::servers::address_key(address);
    let game_dir = app.state::<Paths>().instances().root().join(instance_id).join(wisp_core::instances::GAME_DIR);
    wisp_core::servers::list(&game_dir).into_iter().find(|server| wisp_core::servers::address_key(&server.address) == wanted).map_or_else(|| address.to_string(), |server| server.name)
}

// ── What the Friends page shows ──

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerChatSummary {
    conversation: String,
    /// "own", "friend" or "address".
    kind: &'static str,
    name: String,
    server_id: Option<String>,
    host: Option<String>,
    host_name: Option<String>,
    address: Option<String>,
    /// "running", "starting", "stopped", or "unknown" for other servers we aren't on.
    state: &'static str,
    players: Vec<String>,
    online: Option<u32>,
    max_players: Option<u32>,
    /// The name we speak as, once known.
    player: Option<String>,
    can_send: bool,
    why: Option<String>,
    /// The number to say in the game's chat to show which player we are, playing on a phone.
    proof: Option<String>,
    notice: Option<String>,
    muted: bool,
    unread: usize,
    last: Option<ServerMessage>,
    playing: bool,
    shared: Option<bool>,
    silenced: Vec<String>,
}

fn summary(app: &AppHandle, place: &Place) -> ServerChatSummary {
    let conversation = place.key();
    let (entry, unread, last) = chats(app, |chats| {
        let entry = chats.entry(&conversation).cloned().unwrap_or_default();
        let unread = chats.unread(&conversation);
        (entry, unread, chats.lines(&conversation).last().map(shown))
    });
    let mut summary = ServerChatSummary {
        conversation: conversation.clone(),
        kind: "address",
        name: entry.name.clone(),
        server_id: None,
        host: None,
        host_name: None,
        address: None,
        state: "unknown",
        players: Vec::new(),
        online: None,
        max_players: None,
        player: None,
        can_send: false,
        why: None,
        proof: None,
        notice: None,
        muted: entry.muted,
        unread,
        last,
        playing: playing_on(app, place),
        shared: None,
        silenced: Vec::new(),
    };
    match place {
        Place::Own(id) => {
            summary.kind = "own";
            summary.server_id = Some(id.clone());
            summary.shared = hosting::chat::shared_now(app, id);
            summary.silenced = entry.silenced;
            if let Some(own) = hosting::chat::look(app, id) {
                summary.name = own.name;
                summary.state = own.state;
                summary.online = Some(own.players.len() as u32);
                summary.players = own.players;
                summary.max_players = Some(own.max_players);
            }
            summary.player = my_name(app);
            summary.why = match summary.state {
                _ if summary.player.is_none() => Some("Add a Minecraft account first, so your messages have a name.".into()),
                "running" => None,
                "starting" => Some(format!("{} is starting. You can write once it's up.", summary.name)),
                _ => Some(format!("{} is stopped. Start it to write in its chat.", summary.name)),
            };
        }
        Place::Friend { code, server_id } => {
            let host = social::friend_name(app, code);
            let card = social::card_of(app, code, server_id);
            let follow = lock(&app.state::<ServerChatState>().following).get(&conversation).cloned().unwrap_or_default();
            summary.kind = "friend";
            summary.server_id = Some(server_id.clone());
            summary.host = Some(code.clone());
            summary.name = server_name(app, code, server_id);
            summary.state = match &card {
                Some(card) if card.online => "running",
                Some(card) if card.starting => "starting",
                _ => "stopped",
            };
            summary.online = card.as_ref().map(|card| card.players);
            summary.max_players = card.as_ref().map(|card| card.max_players);
            summary.player = follow.player.clone();
            let silent = follow.silent(now_ms());
            summary.why = if social::is_on(app) {
                follow.why(&follow::Server { name: &summary.name, host: &host, host_on: social::is_online(app, code), state: summary.state }, now_ms())
            } else {
                Some("Turn on Friends to follow this chat.".into())
            };
            summary.proof = follow.proof.filter(|_| follow.refused.is_some());
            // Said above the chat only when it would otherwise look like nobody's talking.
            summary.notice = (silent && summary.state == "running").then(|| format!("{host}'s Wisp isn't passing this chat on, so new messages only show up here while you play."));
            summary.host_name = Some(host);
        }
        Place::Address(address) => {
            summary.address = Some(address.clone());
            if summary.name.is_empty() {
                summary.name.clone_from(address);
            }
            if summary.playing {
                summary.state = "running";
            }
            summary.player = my_name(app).filter(|_| summary.playing);
            summary.why = Some(if summary.playing {
                "Wisp can show this chat, but only the game can write in it: the server isn't hosted with Wisp.".into()
            } else {
                "You aren't on this server. Wisp shows its chat while you play there, but can't write in it: it isn't hosted with Wisp.".into()
            });
        }
    }
    summary.can_send = summary.why.is_none();
    summary
}

fn summaries(app: &AppHandle) -> Vec<ServerChatSummary> {
    let mut places: Vec<Place> = hosting::chat::ids(app).into_iter().map(Place::Own).collect();
    places.extend(friend_servers(app).into_iter().map(|(code, server_id, _)| Place::Friend { code, server_id }));
    let mut others: Vec<(i64, Place)> = chats(app, |chats| chats.entries().iter().filter(|(_, entry)| !entry.hidden).filter_map(|(key, entry)| Place::parse(key).map(|place| (entry.seen, place))).collect::<Vec<_>>());
    others.retain(|(_, place)| matches!(place, Place::Address(_)));
    others.sort_by_key(|(seen, _)| std::cmp::Reverse(*seen));
    places.extend(others.into_iter().map(|(_, place)| place));
    places.iter().map(|place| summary(app, place)).collect()
}

#[tauri::command]
pub async fn get_server_chats(app: AppHandle) -> Result<Vec<ServerChatSummary>, String> {
    Ok(summaries(&app))
}

#[tauri::command]
pub async fn set_server_chat_muted(conversation: String, muted: bool, app: AppHandle) -> Result<Vec<ServerChatSummary>, String> {
    let place = Place::parse(&conversation).ok_or("There's no such conversation.")?;
    // One that's listed for a role may have nothing kept yet, its name included.
    let name = match &place {
        Place::Friend { code, server_id } => server_name(&app, code, server_id),
        _ => String::new(),
    };
    chats(&app, |chats| {
        chats.edit(&conversation, |entry| {
            entry.muted = muted;
            if entry.name.is_empty() {
                entry.name = name;
            }
        });
    });
    list_changed(&app);
    Ok(summaries(&app))
}

/// Takes a friend's or another server off the list, with what was kept of its chat. It comes back
/// when you join it again.
#[tauri::command]
pub async fn forget_server_chat(conversation: String, app: AppHandle) -> Result<Vec<ServerChatSummary>, String> {
    match Place::parse(&conversation) {
        Some(Place::Friend { .. } | Place::Address(_)) => {}
        Some(Place::Own(_)) => return Err("Servers you host stay on the list. Delete the server on its page to take it away.".into()),
        None => return Err("There's no such conversation.".into()),
    }
    chats(&app, |chats| {
        chats.forget(&conversation);
        // Remembered as taken away, or a role on it would bring it straight back.
        chats.edit(&conversation, |entry| entry.hidden = true);
    });
    lock(&app.state::<ServerChatState>().following).remove(&conversation);
    notifications::read_for(&app, &Target::Conversation { conversation });
    list_changed(&app);
    Ok(summaries(&app))
}

/// Whether friends on a server of ours may follow its chat from their Wisp.
#[tauri::command]
pub async fn set_server_chat_shared(server_id: String, shared: bool, app: AppHandle) -> Result<Vec<ServerChatSummary>, String> {
    chats(&app, |chats| chats.edit(&Place::Own(server_id.clone()).key(), |entry| {
            // What was said while it was off stays with the host.
            if shared {
                entry.shared_since = now_ms();
            }
            entry.shared = Some(shared);
        }));
    hosting::chat::rules_changed(&app, &server_id);
    list_changed(&app);
    Ok(summaries(&app))
}

/// Whether a player may write on a server of ours from their Wisp.
#[tauri::command]
pub async fn set_server_chat_silenced(server_id: String, name: String, silenced: bool, app: AppHandle) -> Result<Vec<ServerChatSummary>, String> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 16 {
        return Err("That isn't a Minecraft name.".into());
    }
    let friend = hosting::chat::friend_playing(&app, &server_id, &name);
    chats(&app, |chats| {
        chats.edit(&Place::Own(server_id.clone()).key(), |entry| {
            entry.silenced_friends.retain(|(_, player)| !player.eq_ignore_ascii_case(&name));
            entry.silenced.retain(|player| !player.eq_ignore_ascii_case(&name));
            if silenced {
                entry.silenced.push(name.clone());
                entry.silenced_friends.extend(friend.map(|friend| (friend, name.clone())));
            }
        });
    });
    hosting::chat::rules_changed(&app, &server_id);
    list_changed(&app);
    Ok(summaries(&app))
}

// ── The chat commands, for `server:` conversations (called from social.rs) ──

pub fn messages(app: &AppHandle, conversation: &str) -> Vec<ServerMessage> {
    chats(app, |chats| chats.lines(conversation).iter().map(shown).collect())
}

/// A conversation was opened or read.
pub fn read(app: &AppHandle, conversation: &str) {
    if chats(app, |chats| chats.mark_read(conversation)) {
        list_changed(app);
    }
    notifications::read_for(app, &Target::Conversation { conversation: conversation.to_string() });
}

pub async fn send(app: &AppHandle, conversation: &str, text: &str) -> Result<Vec<ServerMessage>, String> {
    let place = Place::parse(conversation).ok_or("There's no such conversation.")?;
    let text = say::clean(text);
    if text.is_empty() {
        return Err("Write something first.".into());
    }
    if let Some(why) = summary(app, &place).why {
        return Err(why);
    }
    match place {
        Place::Own(id) => hosting::chat::say_as_host(app, &id, &text).await?,
        Place::Friend { code, server_id } => {
            let player = lock(&app.state::<ServerChatState>().following).get(conversation).and_then(|follow| follow.player.clone()).or_else(|| my_name(app)).unwrap_or_default();
            let id = chats(app, |chats| follow::sending(chats, conversation, player, &text, now_ms()));
            list_changed(app);
            hand_over(app, code, server_id, id, text);
        }
        Place::Address(_) => return Err("Wisp can't write on this server.".into()),
    }
    Ok(messages(app, conversation))
}

pub fn retry(app: &AppHandle, conversation: &str, id: &str) -> Result<Vec<ServerMessage>, String> {
    let Some(Place::Friend { code, server_id }) = Place::parse(conversation) else {
        return Err("That message can't be sent again.".into());
    };
    let text = chats(app, |chats| follow::again(chats, conversation, id)).ok_or("That message is gone.")?;
    hand_over(app, code, server_id, id.to_string(), text);
    Ok(messages(app, conversation))
}

pub fn delete(app: &AppHandle, conversation: &str, id: &str) -> Result<Vec<ServerMessage>, String> {
    let deleted = chats(app, |chats| chats.lines(conversation).iter().any(|kept| kept.mine && kept.line.id == id) && chats.delete(conversation, id));
    if !deleted {
        return Err("Only your own messages can be deleted.".into());
    }
    list_changed(app);
    Ok(messages(app, conversation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wisp_core::social::Delivery;

    fn line(id: &str, player: &str, text: &str, at: i64) -> ChatLine {
        ChatLine { id: id.into(), player: player.into(), text: text.into(), at, action: false, wisp: false, sent_as: None }
    }

    fn kept(line: ChatLine, delivery: Option<Delivery>) -> Kept {
        Kept { line, mine: delivery.is_some(), delivery, problem: None }
    }

    #[test]
    fn only_whats_new_and_recent_is_news() {
        let now = 100 * 60 * 1000;
        let had = [kept(line("a", "Bob", "hi", now), None)];
        let mine = |id: &str| Kept { mine: true, ..kept(line(id, "Alex", "me", now), None) };
        // A line that comes again with one of ours isn't news, nor is one from long ago.
        assert_eq!(news(&had, &[kept(line("a", "Bob", "hi", now), None), mine("b")], now), None);
        assert_eq!(news(&had, &[kept(line("old", "Bob", "earlier", now - NEWS_MS), None)], now), None);
        let arrived = [kept(line("c", "Bob", "first", now), None), kept(line("d", "Cleo", "second", now), None), mine("e")];
        assert_eq!(news(&had, &arrived, now).map(|line| line.id).as_deref(), Some("d"));
    }
}
