//! Friends inside the app: the relay connection while Friends is on, applying what arrives,
//! telling friends what you're up to (every few minutes, and when a game starts or stops), chat
//! with delivery and read receipts, short friend codes, and the commands the Friends page calls.
//! The rules and the wire format live in wisp_core::social (and friend_codes).

use std::collections::HashMap;
use std::sync::{Arc, Mutex as SyncMutex};

use serde::Serialize;
use tauri::async_runtime::{JoinHandle, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use wisp_core::friend_codes::{self, FriendCard, Typed};
use wisp_core::friend_names;
use wisp_core::home::instance_label;
use wisp_core::notifications::{Action, Category, Notification, Target};
use wisp_core::social::{
    self, Applied, Availability, Blocked, ChatKind, ChatLog, ChatMessage, ChatStore, ClientNotification, Delivery, Friend, FriendRequest, Message, Net, Party, PartyInvite,
    Profile, Received, ServerCard, ServerInvite, SocialData, SocialStore, Status, StreamExt,
};

use crate::{notifications, server_chat};
use crate::{Launches, Paths, now_ms};

/// Sent whenever friends change (payload: null).
pub const SOCIAL_EVENT: &str = "social";
/// Sent when a conversation changes: a message in or out, a receipt (payload: the conversation).
pub const CHAT_EVENT: &str = "chat";
/// Sent while a friend writes (payload: conversation and who).
pub const TYPING_EVENT: &str = "typing";
/// Our own messages older than this aren't sent again by themselves.
const RETRY_WITHIN_MS: i64 = 24 * 60 * 60 * 1000;
/// One "typing" per conversation at most this often.
const TYPING_EVERY_MS: i64 = 3000;

/// A friend's latest word about themselves.
#[derive(Clone)]
struct Seen {
    status: Status,
    hosting: Vec<ServerCard>,
    availability: Availability,
    note: Option<String>,
    /// When they said it (Unix ms).
    at: i64,
}

pub struct Social {
    store: SocialStore,
    data: SyncMutex<SocialData>,
    net: Mutex<Option<Arc<Net>>>,
    tasks: SyncMutex<Vec<JoinHandle<()>>>,
    presence: SyncMutex<HashMap<String, Seen>>,
    /// When each friend last got our presence (Unix ms), so hellos don't echo.
    greeted: SyncMutex<HashMap<String, i64>>,
    chat_store: ChatStore,
    chat: SyncMutex<ChatLog>,
    /// When we last said we're typing, per conversation.
    typing_sent: SyncMutex<HashMap<String, i64>>,
    /// When our friend card was last filed.
    card_filed: SyncMutex<Option<i64>>,
}

impl Social {
    pub fn new(dir: std::path::PathBuf) -> Self {
        let store = SocialStore::new(&dir);
        let data = store.load();
        let chat_store = ChatStore::new(&dir);
        let chat = chat_store.load();
        Self {
            store,
            data: SyncMutex::new(data),
            net: Mutex::new(None),
            tasks: SyncMutex::new(Vec::new()),
            presence: SyncMutex::new(HashMap::new()),
            greeted: SyncMutex::new(HashMap::new()),
            chat_store,
            chat: SyncMutex::new(chat),
            typing_sent: SyncMutex::new(HashMap::new()),
            card_filed: SyncMutex::new(None),
        }
    }

    /// Changes the chat log and saves it.
    fn chat<T>(&self, change: impl FnOnce(&mut ChatLog) -> T) -> T {
        let mut log = self.chat.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let result = change(&mut log);
        let _ = self.chat_store.save(&log);
        result
    }

    fn read_chat<T>(&self, read: impl FnOnce(&ChatLog) -> T) -> T {
        read(&self.chat.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub(crate) fn data(&self) -> std::sync::MutexGuard<'_, SocialData> {
        self.data.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Changes the data and saves it.
    fn change<T>(&self, change: impl FnOnce(&mut SocialData) -> T) -> T {
        let mut data = self.data();
        let result = change(&mut data);
        let _ = self.store.save(&data);
        result
    }

    fn my_code(&self) -> String {
        self.change(|data| social::code_of(&data.keys().public_key()))
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, HashMap<String, Seen>> {
        self.presence.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

// ── A linked phone (see companion.rs) ──

/// What a linked phone needs to be this player in Friends by itself, so it works while this
/// computer is off: the friends key, everyone it knows, and what was said since `since`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ForPhone {
    enabled: bool,
    data: Option<SocialData>,
    chats: Vec<PhoneChat>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PhoneChat {
    conversation: String,
    read: i64,
    messages: Vec<ChatMessage>,
}

pub(crate) fn for_phone(app: &AppHandle, since: i64) -> Result<ForPhone, String> {
    let social = app.state::<Social>();
    if !social.data().enabled {
        return Ok(ForPhone { enabled: false, data: None, chats: Vec::new() });
    }
    let mut data = social.change(|data| {
        data.keys();
        data.clone()
    });
    data.profile = profile(app, &data);
    // Phones that only know of one group.
    data.party = data.parties.first().cloned().into_iter().collect();
    let chats = social.read_chat(|log| {
        log.conversations
            .iter()
            .map(|(conversation, messages)| PhoneChat {
                conversation: conversation.clone(),
                read: log.read.get(conversation).copied().unwrap_or(0),
                // Ticks move on old messages too, so the last few always go.
                messages: messages.iter().enumerate().filter(|(index, message)| message.at > since || index + 20 >= messages.len()).map(|(_, message)| message.clone()).collect(),
            })
            .collect()
    });
    Ok(ForPhone { enabled: true, data: Some(data), chats })
}

/// Something the player said from their phone (which sent it itself): kept here too.
pub(crate) fn said_on_phone(app: &AppHandle, conversation: String, message: ChatMessage) -> Result<(), String> {
    let social = app.state::<Social>();
    let me = social.my_code();
    recipients(&social, &conversation, &me)?;
    let message = ChatMessage { from: me, text: social::clean_chat(&message.text), kind: ChatKind::Text, ..message };
    let new = social.chat(|log| {
        log.mark_read(&conversation, now_ms());
        // One that failed here and went from the phone has gone.
        let (id, waiting) = (message.id.clone(), log.get(&conversation, &message.id).is_some_and(|known| known.delivery != Some(Delivery::Sent)));
        log.add(&conversation, message) || (waiting && log.set_delivery(&conversation, &id, Delivery::Sent))
    });
    if new {
        chat_changed(app, &conversation);
    }
    Ok(())
}

fn changed(app: &AppHandle) {
    let _ = app.emit(SOCIAL_EVENT, ());
}

fn chat_changed(app: &AppHandle, conversation: &str) {
    let _ = app.emit(CHAT_EVENT, conversation);
}

/// Whether the player set themselves busy (alerts stay quiet).
pub fn is_busy(app: &AppHandle) -> bool {
    app.try_state::<Social>().is_some_and(|social| social.data().availability == Availability::Busy)
}

/// The name friends see: the one set on the Friends page, else the Minecraft account's.
fn profile(app: &AppHandle, data: &SocialData) -> Profile {
    let mut profile = data.profile.clone();
    if profile.name.trim().is_empty() {
        profile.name = app.try_state::<Paths>().and_then(|paths| paths.accounts().active()).map_or_else(|| "Wisp player".to_string(), |account| account.name);
    }
    profile
}

/// A friend's name (their nickname if given), or a short form of their code.
pub(crate) fn friend_name(app: &AppHandle, code: &str) -> String {
    app.state::<Social>().data().name_of(code)
}

pub(crate) fn is_friend(app: &AppHandle, code: &str) -> bool {
    app.state::<Social>().data().is_friend(code)
}

/// Friends is turned on.
pub(crate) fn is_on(app: &AppHandle) -> bool {
    app.state::<Social>().data().enabled
}

/// We appear offline to friends.
pub(crate) fn is_invisible(app: &AppHandle) -> bool {
    app.state::<Social>().data().availability == Availability::Invisible
}

/// Whether a friend is on, by their last word.
pub(crate) fn is_online(app: &AppHandle, code: &str) -> bool {
    app.state::<Social>().seen().get(code).is_some_and(|seen| now_ms() - seen.at < social::PRESENCE_TTL_MS && seen.status != Status::Offline)
}

/// A friend's server as they last described it, while they're on and it's up (or coming up).
pub(crate) fn card_of(app: &AppHandle, code: &str, server_id: &str) -> Option<ServerCard> {
    app.state::<Social>().seen().get(code).filter(|seen| now_ms() - seen.at < social::PRESENCE_TTL_MS && seen.status != Status::Offline).and_then(|seen| seen.hosting.iter().find(|server| server.id == server_id).cloned())
}

async fn net(app: &AppHandle) -> Option<Arc<Net>> {
    app.state::<Social>().net.lock().await.clone()
}

/// Sends a message to one friend: done once a relay has it.
pub(crate) async fn send(app: &AppHandle, code: &str, message: &Message) -> Result<(), String> {
    let net = net(app).await.ok_or("Friends is off.")?;
    let to = social::parse_code(code).map_err(|error| error.to_string())?;
    net.send(&to, message).await.map(|_| ()).map_err(|error| format!("Couldn't reach the relays: {error}"))
}

/// Wraps a message for a friend without sending it, so it can be sent again unchanged.
pub(crate) async fn wrap_for(app: &AppHandle, code: &str, message: &Message) -> Result<social::Event, String> {
    let net = net(app).await.ok_or("Friends is off.")?;
    let to = social::parse_code(code).map_err(|error| error.to_string())?;
    social::wrap(net.keys(), &to, message).map_err(|error| error.to_string())
}

/// Sends a wrap made by `wrap_for` (again).
pub(crate) async fn publish(app: &AppHandle, event: &social::Event) -> Result<usize, String> {
    let net = net(app).await.ok_or("Friends is off.")?;
    net.publish(event).await.map(|sent| sent.relays).map_err(|error| format!("Couldn't reach the relays: {error}"))
}

/// How many relays the friends connection has right now (0 when it's off).
pub(crate) async fn relays_connected(app: &AppHandle) -> usize {
    match net(app).await {
        Some(net) => net.connected().await,
        None => 0,
    }
}

/// What we're doing right now, for presence.
fn my_status(app: &AppHandle, share: bool) -> Status {
    let Some(launches) = app.try_state::<Launches>() else {
        return Status::Online;
    };
    let running = launches.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().find_map(|(id, slot)| match slot.last {
        wisp_core::launch::LaunchUpdate::Running { started_at } => Some((id.clone(), slot.world.clone(), started_at)),
        _ => None,
    });
    let Some((id, world, since)) = running else {
        return Status::Online;
    };
    if !share {
        return Status::Playing { label: None, world: None, since };
    }
    let paths = app.try_state::<Paths>();
    let instance = paths.as_ref().and_then(|paths| paths.instances().get(&id));
    let world_name = match (&world, &paths) {
        (Some(folder), Some(paths)) => paths.instances().game_dir(&id).and_then(|game| wisp_core::worlds::world_dir(&game, folder)).and_then(|dir| wisp_core::worlds::read_info(&dir)).map(|info| info.name),
        _ => None,
    };
    Status::Playing { label: instance.as_ref().map(instance_label), world: world_name, since }
}

/// Our presence for one friend: invisible goes out as offline, with nothing hosted shown.
fn presence_for(app: &AppHandle, data: &SocialData, friend: &str, hello: bool) -> Message {
    let profile = profile(app, data);
    if data.availability == Availability::Invisible {
        return Message::Presence { profile, status: Status::Offline, hosting: Vec::new(), hello, availability: Availability::Online, note: None, sent: Some(now_ms()), groups: true };
    }
    Message::Presence {
        profile,
        status: my_status(app, data.share_activity),
        hosting: crate::hosting::cards_for(app, friend),
        hello,
        availability: data.availability,
        note: data.status_text.clone(),
        sent: Some(now_ms()), groups: true
    }
}

/// Tells every friend what we're up to, and which of our servers they can join.
pub async fn announce(app: &AppHandle) {
    announce_with(app, false).await;
}

/// `hello` asks friends to answer with theirs at once (we've just come online).
async fn announce_with(app: &AppHandle, hello: bool) {
    let Some(net) = net(app).await else {
        return;
    };
    let messages: Vec<(String, Message)> = {
        let social = app.state::<Social>();
        let data = social.data();
        data.friends.iter().map(|friend| (friend.code.clone(), presence_for(app, &data, &friend.code, hello))).collect()
    };
    for (code, message) in messages {
        if let Ok(to) = social::parse_code(&code) {
            let _ = net.send(&to, &message).await;
            app.state::<Social>().greeted.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(code, now_ms());
        }
    }
}

/// Answers a friend who's just come online with our presence, so each sees the other at once.
/// Not if they had it in the last minute (their hello and our heartbeat can cross).
fn greet(app: &AppHandle, code: &str) {
    let now = now_ms();
    {
        let social = app.state::<Social>();
        let mut greeted = social.greeted.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if greeted.get(code).is_some_and(|at| now - at < 60_000) {
            return;
        }
        greeted.insert(code.to_string(), now);
    }
    let (app, code) = (app.clone(), code.to_string());
    tauri::async_runtime::spawn(async move {
        let message = presence_for(&app, &app.state::<Social>().data(), &code, false);
        let _ = send(&app, &code, &message).await;
    });
}

/// The face of the skin worn now (with any worn cosmetic), as friends see it.
fn worn_face(app: &AppHandle) -> Option<String> {
    use base64::Engine;
    let paths = app.try_state::<Paths>()?;
    let worn = crate::worn_skin(&paths.data)?;
    let face = wisp_core::skins::face_png(&worn.png)?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(face)))
}

/// Puts the worn skin's face on our profile; true if it changed.
fn refresh_face(app: &AppHandle) -> bool {
    let Some(face) = worn_face(app) else {
        return false;
    };
    app.state::<Social>().change(|data| {
        if data.profile.face.as_deref() == Some(face.as_str()) {
            return false;
        }
        data.profile.face = Some(face);
        true
    })
}

/// After the worn skin or cosmetic changes: friends see the new face straight away.
pub fn skin_changed(app: &AppHandle) {
    if !app.state::<Social>().data().enabled {
        return;
    }
    if refresh_face(app) {
        changed(app);
        announce_soon(app);
        file_card_soon(app);
    }
}

/// Presence soon, without holding up whoever asked (a game starting, say).
pub fn announce_soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { announce(&app).await });
}

/// Files our friend card (what our short code leads to) on the relays.
async fn file_card(app: &AppHandle) {
    let Some(net) = net(app).await else {
        return;
    };
    let profile = profile(app, &app.state::<Social>().data());
    let Ok(event) = friend_codes::card_event(net.keys(), &profile, now_ms()) else {
        return;
    };
    if net.publish(&event).await.is_ok() {
        *app.state::<Social>().card_filed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(now_ms());
    }
    file_name_card(app, &net, &profile).await;
}

/// The Minecraft name others find us by: the account playing now.
fn minecraft_name(app: &AppHandle) -> Option<String> {
    app.try_state::<Paths>().and_then(|paths| paths.accounts().active()).and_then(|account| friend_names::tidy(&account.name))
}

/// Files the card that finds us by our Minecraft name, taking back one under an old name (or
/// all of it, once we'd rather not be found).
async fn file_name_card(app: &AppHandle, net: &Net, profile: &Profile) {
    let social = app.state::<Social>();
    let (findable, listed) = {
        let data = social.data();
        (data.findable_by_name, data.listed_name.clone())
    };
    let current = if findable { minecraft_name(app) } else { None };
    if let Some(old) = listed.filter(|old| Some(old) != current.as_ref()) {
        if let Ok(event) = friend_names::withdraw_event(net.keys(), &old) {
            if net.publish(&event).await.is_ok() {
                social.change(|data| data.listed_name = None);
            }
        }
    }
    if let Some(name) = current {
        if let Ok(event) = friend_names::card_event(net.keys(), &name, profile, now_ms()) {
            if net.publish(&event).await.is_ok() {
                social.change(|data| data.listed_name = Some(name));
            }
        }
    }
}

/// Files our cards again soon: the playing account changed, say.
pub fn file_card_soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { file_card(&app).await });
}

/// The same to several people at once: each send waits for a relay to take it. How many it reached.
async fn send_all(app: &AppHandle, to: &[String], message: &Message) -> usize {
    let sends: Vec<_> = to
        .iter()
        .map(|code| {
            let (app, code, message) = (app.clone(), code.clone(), message.clone());
            tauri::async_runtime::spawn(async move { send(&app, &code, &message).await.is_ok() })
        })
        .collect();
    let mut reached = 0;
    for sending in sends {
        reached += usize::from(sending.await.unwrap_or(false));
    }
    reached
}

fn my_name(app: &AppHandle) -> String {
    let social = app.state::<Social>();
    let data = social.data().clone();
    profile(app, &data).name
}

/// Tells everyone in a group we lead how it is now.
async fn share_party(app: &AppHandle, id: &str) {
    let name = my_name(app);
    let (party, me) = {
        let social = app.state::<Social>();
        let me = social.my_code();
        let party = social.data().roster(id, &me, &name);
        (party, me)
    };
    if let Some(party) = party {
        send_all(app, &party.others(&me), &Message::PartyUpdate { party }).await;
    }
}

/// What changed in our groups, said in their chats.
fn note_news(app: &AppHandle, before: &[Party]) {
    let social = app.state::<Social>();
    let me = social.my_code();
    let news = social.data().party_news(before, &me);
    for (conversation, about, words) in news {
        note_in_chat(app, &conversation, &about, &words, ChatKind::Notice);
    }
}

/// A line from Wisp in a conversation ("You're friends now"), or a card (an invite).
fn note_in_chat(app: &AppHandle, conversation: &str, from: &str, text: &str, kind: ChatKind) {
    let now = now_ms();
    let message = ChatMessage { kind, ..ChatMessage::new(wisp_core::journal::new_id(now), from, text, now) };
    app.state::<Social>().chat(|log| log.add(conversation, message));
    chat_changed(app, conversation);
}

fn notify_social(app: &AppHandle, notification: Notification) {
    let muted = notification.actor.as_deref().is_some_and(|code| app.state::<Social>().data().friend(code).is_some_and(|friend| friend.muted));
    notifications::push(app, notification, muted);
}

/// "a Moderator", "an Admin".
fn with_article(role: &str) -> String {
    let vowel = role.chars().next().is_some_and(|first| "aeiouAEIOU".contains(first));
    format!("{} {role}", if vowel { "an" } else { "a" })
}

fn note_id(kind: &str, key: &str) -> String {
    format!("{kind}:{key}:{}", now_ms())
}

async fn handle(app: &AppHandle, received: Received) {
    let social = app.state::<Social>();
    let from = social::code_of(&received.from);
    let now = now_ms();
    // A message's own time, for presence and chat; never in the future.
    let at = received.at.min(now);
    // Asking to join and answering only count while someone's waiting on them; typing only for
    // a moment.
    let fresh_for = match received.message {
        Message::JoinRequest { .. } | Message::JoinAnswer { .. } | Message::Moderate { .. } | Message::ModerateAnswer { .. } => Some(social::JOIN_FRESH_MS),
        // Nor is something said long ago said now. What a host passes on and answers counts whenever
        // it gets here.
        Message::ServerChatWatch { .. } | Message::ServerChatSay { .. } => Some(social::JOIN_FRESH_MS),
        Message::Typing { .. } => Some(15_000),
        _ => None,
    };
    if fresh_for.is_some_and(|fresh| now - at > fresh) {
        return;
    }
    let hosting = match &received.message {
        Message::Presence { hosting, .. } => hosting.clone(),
        _ => Vec::new(),
    };
    // Friends' servers say which key their skins are signed with: our games trust it from their
    // next start, so joining from Minecraft's own list shows everyone's skins.
    let keys = match &received.message {
        Message::Presence { hosting, .. } => hosting.iter().filter_map(|server| server.skin_key.clone()).collect(),
        Message::ServerInvite { server } => server.skin_key.clone().into_iter().collect(),
        _ => Vec::<String>::new(),
    };
    let message_id = received.id.clone();
    let is_presence = matches!(received.message, Message::Presence { .. });
    if social.data().is_friend(&from) {
        for key in &keys {
            crate::trust_skin_key(app, key);
        }
    }
    let about_groups = matches!(received.message, Message::PartyJoin { .. } | Message::PartyAsked { .. } | Message::PartyUpdate { .. } | Message::PartyLeave { .. });
    let groups = if about_groups { social.data().parties.clone() } else { Vec::new() };
    let applied = if received.message.is_server_chat() {
        // Nothing about it is kept there, and there's a lot of it: no writing it all to disk each time.
        let mut data = social.data();
        let me = social::code_of(&data.keys().public_key());
        data.apply(&received.id, &from, &me, received.message, now)
    } else {
        let me = social.my_code();
        social.change(|data| data.apply(&received.id, &from, &me, received.message, if is_presence { at } else { now }))
    };
    note_news(app, &groups);
    let name_of = |code: &str| social.data().name_of(code);
    match applied {
        Applied::Nothing => return,
        Applied::NewRequest { from, name } => {
            let note = social.data().incoming.iter().find(|request| request.code == from).and_then(|request| request.note.clone());
            notify_social(
                app,
                Notification::new(note_id("request", &from), Category::FriendRequests, format!("{name} wants to be friends"), now)
                    .body(note.map_or_else(|| "Accept to see what they're playing and chat.".to_string(), |note| format!("\u{201c}{note}\u{201d}")))
                    .actor(&from)
                    .target(Target::Requests)
                    .action(Action::AcceptFriend { code: from.clone() })
                    .action(Action::DeclineFriend { code: from }),
            );
        }
        Applied::BecameFriends { code, name, reply } => {
            if reply {
                let mine = profile(app, &social.data());
                let _ = send(app, &code, &Message::Accept { profile: mine }).await;
                announce_soon(app);
            }
            note_in_chat(app, &format!("friend:{code}"), &code, &format!("You and {name} are friends now. Say hi!"), ChatKind::Notice);
            notify_social(app, Notification::new(note_id("friends", &code), Category::FriendRequests, format!("You and {name} are friends"), now).actor(&code).target(Target::Conversation { conversation: format!("friend:{code}") }));
        }
        Applied::Accepted { code, name } => {
            announce_soon(app);
            note_in_chat(app, &format!("friend:{code}"), &code, &format!("{name} accepted your request. Say hi!"), ChatKind::Notice);
            notify_social(
                app,
                Notification::new(note_id("accepted", &code), Category::FriendRequests, format!("{name} accepted your request"), now)
                    .body("You'll see what they're playing, and you can chat now.")
                    .actor(&code)
                    .target(Target::Conversation { conversation: format!("friend:{code}") }),
            );
        }
        Applied::Removed { code } => {
            social.seen().remove(&code);
            crate::server_chat::friend_gone(app, &code, false);
        }
        Applied::Presence { code, status, hello, availability, note } => {
            // Old news (a message that sat on a relay) still updates "last seen", not the status.
            if now - at < social::PRESENCE_TTL_MS {
                let before = social.seen().get(&code).filter(|seen| now - seen.at < social::PRESENCE_TTL_MS).cloned();
                let was_on = before.as_ref().is_some_and(|seen| seen.status != Status::Offline);
                let was_hosting: Vec<String> = before.as_ref().map(|seen| seen.hosting.iter().map(|server| server.id.clone()).collect()).unwrap_or_default();
                let now_on = status != Status::Offline;
                let started_hosting: Vec<ServerCard> = hosting.iter().filter(|server| !was_hosting.contains(&server.id)).cloned().collect();
                social.seen().insert(code.clone(), Seen { status, hosting, availability, note, at });
                // One of their servers may have come up, or who's on changed.
                crate::server_chat::look_soon(app);
                crate::server_chat::list_changed(app);
                if hello {
                    greet(app, &code);
                    crate::setups::greet(app);
                }
                if now_on && !was_on {
                    crate::hosting::moderation::remind(app, &code);
                }
                let name = name_of(&code);
                if let Some(server) = started_hosting.first() {
                    notify_social(
                        app,
                        Notification::new(note_id("hosting", &code), Category::FriendActivity, format!("{name} is hosting {}", server.name), now)
                            .body("Join from your friends list.")
                            .actor(&code)
                            .target(Target::Friends)
                            .action(Action::JoinServer { code: code.clone(), server_id: server.id.clone() }),
                    );
                } else if now_on && !was_on {
                    notify_social(app, Notification::new(note_id("online", &code), Category::FriendActivity, format!("{name} is online"), now).actor(&code).target(Target::Friends).group(format!("online:{code}")));
                }
            }
        }
        Applied::Invited { from, party_id, party } => {
            note_in_chat(app, &format!("friend:{from}"), &from, &format!("Invited you to {party}"), ChatKind::PartyInvite { party_id: party_id.clone(), party_name: party.clone() });
            notify_social(
                app,
                Notification::new(note_id("party", &from), Category::Invites, format!("{} invited you to {party}", name_of(&from)), now)
                    .body("One chat for all of you. It stays until you leave it.")
                    .actor(&from)
                    .target(Target::Friends)
                    .action(Action::JoinParty { party_id }),
            );
        }
        Applied::PartyChanged { id } => share_party(app, &id).await,
        Applied::PartyUpdated => {}
        Applied::PartyEnded { id, name, out } => {
            social.chat(|log| log.forget(&format!("party:{id}")));
            let title = if out { format!("You're not in {name} anymore") } else { format!("{name} ended") };
            notify_social(app, Notification::new(note_id("party-ended", &id), Category::Invites, title, now).target(Target::Friends));
        }
        Applied::ServerInvited { from, server } => {
            let card = social.data().server_invites.iter().rev().find(|invite| invite.from == from && invite.server.name == server).map(|invite| invite.server.clone());
            if let Some(card) = &card {
                note_in_chat(app, &format!("friend:{from}"), &from, &format!("Invited you to {server}"), ChatKind::ServerInvite { server: card.clone() });
            }
            let mut notification = Notification::new(note_id("server", &from), Category::Invites, format!("{} invited you to {server}", name_of(&from)), now).body("Wisp sets up the mods and joins for you.").actor(&from).target(Target::Conversation { conversation: format!("friend:{from}") });
            if let Some(card) = card {
                notification = notification.action(Action::JoinServer { code: from.clone(), server_id: card.id });
            }
            notify_social(app, notification);
        }
        Applied::JoinRequested { from, server_id, session, offer, player } => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { crate::hosting::answer_join(&app, from, server_id, session, offer, player).await });
        }
        Applied::SetupArrived { from, setup, part, parts } => {
            crate::setups::arrived(app, from, setup, part, parts);
            return;
        }
        Applied::SetupAnswered { from, id, rev, following } => {
            crate::setups::answered(app, &from, &id, rev, following);
            return;
        }
        Applied::SetupEnded { from, id } => {
            crate::setups::ended(app, &from, &id);
            return;
        }
        Applied::JoinReported { from, server_id, report } => {
            let name = name_of(&from);
            crate::connections::received(app, &name, server_id, report);
        }
        Applied::RoleGiven { from, server, role } => {
            notify_social(
                app,
                Notification::new(note_id("role", &from), Category::Invites, format!("{} made you {} on {server}", name_of(&from), with_article(&role)), now)
                    .body("Moderate it from your Servers page, without joining.")
                    .actor(&from)
                    .target(Target::Page { page: "servers".into() }),
            );
        }
        Applied::RoleTaken { from, server } => {
            notify_social(app, Notification::new(note_id("role", &from), Category::Invites, format!("{} took your role on {server} away", name_of(&from)), now).actor(&from).target(Target::Friends));
        }
        Applied::ModerateRequested { from, server_id, session, action } => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { crate::hosting::moderation::answer(app, from, server_id, session, action).await });
        }
        Applied::ModerateAnswered { session, view, error, .. } => crate::hosting::moderation::answered(&session, view, error),
        Applied::ServerChatWatched { from, server_id, after, open } => {
            tauri::async_runtime::spawn(crate::hosting::chat::watched(app.clone(), from, server_id, after, open));
            return;
        }
        Applied::ServerChatSaying { from, server_id, id, text } => {
            tauri::async_runtime::spawn(crate::hosting::chat::saying(app.clone(), from, server_id, id, text));
            return;
        }
        Applied::ServerChatArrived { from, server_id, lines, player, refused, quiet, proof } => {
            crate::server_chat::arrived(app, &from, &server_id, lines, wisp_core::server_chat::follow::Answer { player, refused, quiet, proof });
            return;
        }
        Applied::ServerChatAnswered { from, server_id, id, line, error } => {
            crate::server_chat::answered(app, &from, &server_id, &id, line, error);
            return;
        }
        Applied::JoinAnswered { session, offer, server, error, starting, .. } => {
            crate::hosting::answered(app, &session, crate::hosting::Answer { offer, server, error, starting });
        }
        Applied::Chat { from, conversation, text, id, reply_to, sent } => {
            let id = id.unwrap_or(message_id);
            let message = ChatMessage { reply_to, ..ChatMessage::new(id.clone(), &from, &text, social::chat_time(at, sent)) };
            if !social.chat(|log| log.add(&conversation, message)) {
                return;
            }
            chat_changed(app, &conversation);
            // It arrived: their ticks move on (and to "read" if it's on screen).
            let party_id = conversation.strip_prefix("party:").map(str::to_string);
            let viewing = is_viewing(app, &conversation);
            let read = viewing && social.data().read_receipts;
            if viewing {
                social.chat(|log| log.mark_read(&conversation, now_ms()));
            }
            {
                let (app, from, ids) = (app.clone(), from.clone(), vec![id.clone()]);
                tauri::async_runtime::spawn(async move {
                    let _ = send(&app, &from, &Message::Receipt { ids, party_id, read }).await;
                });
            }
            let (title, body) = headline(&social.data(), &conversation, &from, &text);
            notify_social(app, Notification::new(note_id("chat", &id), Category::Messages, title, at).body(body).actor(&from).target(Target::Conversation { conversation: conversation.clone() }).group(format!("chat:{conversation}")));
        }
        Applied::Receipt { from, conversation, ids, read } => {
            if social.chat(|log| log.receipt(&conversation, &ids, &from, read)) > 0 {
                chat_changed(app, &conversation);
            }
            return;
        }
        Applied::Typing { from, conversation } => {
            #[derive(Clone, Serialize)]
            #[serde(rename_all = "camelCase")]
            struct Typing {
                conversation: String,
                from: String,
                name: String,
            }
            let name = name_of(&from);
            let _ = app.emit(TYPING_EVENT, Typing { conversation, from, name });
            return;
        }
    }
    changed(app);
}

/// What a message's notification says: who wrote, or the group with who wrote in front. It's given
/// the data rather than the lock on it: asking for that twice in one go would wait for itself forever.
fn headline(data: &SocialData, conversation: &str, from: &str, text: &str) -> (String, String) {
    let name = data.name_of(from);
    if let Some(id) = conversation.strip_prefix("party:") {
        let group = data.party(id).map_or_else(|| "Group".to_string(), |party| party.name.clone());
        return (group, format!("{name}: {text}"));
    }
    (name, text.to_string())
}

/// Whether a conversation is on screen in a focused window.
pub(crate) fn is_viewing(app: &AppHandle, conversation: &str) -> bool {
    let focused = app.get_webview_window("main").is_some_and(|window| window.is_focused().unwrap_or(false));
    focused && notifications::viewing(app).as_deref() == Some(conversation)
}

/// Sends our messages that didn't go, from the last day.
async fn retry_undelivered(app: &AppHandle) {
    let social = app.state::<Social>();
    let me = social.my_code();
    let now = now_ms();
    let waiting: Vec<(String, ChatMessage)> = social.read_chat(|log| log.undelivered(&me)).into_iter().filter(|(_, message)| now - message.at < RETRY_WITHIN_MS && now - message.at > 20_000).collect();
    for (conversation, message) in waiting {
        deliver(app, &conversation, &message).await;
    }
}

/// Sends one of our messages to whoever the conversation goes to, and records how it went.
async fn deliver(app: &AppHandle, conversation: &str, message: &ChatMessage) {
    let social = app.state::<Social>();
    let me = social.my_code();
    let Ok((to, party_id)) = recipients(&social, conversation, &me) else {
        social.chat(|log| log.set_delivery(conversation, &message.id, Delivery::Failed));
        chat_changed(app, conversation);
        return;
    };
    let wire = Message::Chat { id: Some(message.id.clone()), party_id, text: message.text.clone(), reply_to: message.reply_to.clone(), sent: Some(message.at) };
    let delivered = send_all(app, &to, &wire).await;
    let state = if delivered > 0 || to.is_empty() { Delivery::Sent } else { Delivery::Failed };
    social.chat(|log| log.set_delivery(conversation, &message.id, state));
    chat_changed(app, conversation);
}

/// Connects and starts listening. Safe to call when already on.
pub async fn start(app: &AppHandle) -> Result<(), String> {
    let social = app.state::<Social>();
    if social.net.lock().await.is_some() {
        return Ok(());
    }
    // The skin may have changed while Friends was off.
    refresh_face(app);
    let me = social.my_code();
    let (keys, relays, renewed) = social.change(|data| (data.keys(), data.relays.clone(), data.renew_parties(&me)));
    let (net, mut events) = Net::connect(keys.clone(), &relays).await.map_err(|error| error.to_string())?;
    let net = Arc::new(net);
    *social.net.lock().await = Some(net);

    let listener = {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(notification) = events.next().await {
                match notification {
                    ClientNotification::Event { event, .. } => {
                        if let Some(received) = social::unwrap(&keys, &event) {
                            handle(&app, received).await;
                        }
                    }
                    ClientNotification::Shutdown => break,
                    _ => {}
                }
            }
        })
    };
    let heartbeat = {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            // Give the relays a moment to settle before the first hello.
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            for id in renewed {
                share_party(&app, &id).await;
            }
            // The first says hello: friends answer at once, so who's on shows straight away.
            let mut hello = true;
            loop {
                announce_with(&app, hello).await;
                let filed = *app.state::<Social>().card_filed.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if filed.is_none_or(|at| now_ms() - at > friend_codes::REFILE_EVERY.as_millis() as i64) {
                    file_card(&app).await;
                }
                retry_undelivered(&app).await;
                hello = false;
                crate::logs::noise(wisp_core::applog::Category::Friends, "social::heartbeat", "Sent presence heartbeat to friends");
                changed(&app);
                tokio::time::sleep(social::PRESENCE_EVERY).await;
            }
        })
    };
    social.tasks.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).extend([listener, heartbeat]);
    Ok(())
}

/// Reconnects at startup if Friends was on when Wisp last closed.
pub fn start_if_enabled(app: &AppHandle) {
    if !app.state::<Social>().data().enabled {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match start(&app).await {
            Ok(()) => {
                crate::logs::info(wisp_core::applog::Category::Friends, "social", "Friends service connected to relays");
                changed(&app);
            }
            Err(error) => {
                crate::logs::warn(wisp_core::applog::Category::Friends, "social", &format!("Friends service failed to start: {error}"));
            }
        }
    });
}

/// Says goodbye (friends see you offline) and disconnects.
pub async fn stop(app: &AppHandle) {
    let social = app.state::<Social>();
    let Some(net) = social.net.lock().await.take() else {
        return;
    };
    let (friends, profile) = {
        let data = social.data();
        (data.friends.iter().map(|friend| friend.code.clone()).collect::<Vec<_>>(), profile(app, &data))
    };
    for code in friends {
        if let Ok(to) = social::parse_code(&code) {
            let _ = net.send(&to, &Message::Presence { profile: profile.clone(), status: Status::Offline, hosting: Vec::new(), hello: false, availability: Availability::Online, note: None, sent: Some(now_ms()), groups: true }).await;
        }
    }
    for task in social.tasks.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).drain(..) {
        task.abort();
    }
    net.shutdown().await;
    social.seen().clear();
}

// ── What the Friends page shows ──

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendView {
    #[serde(flatten)]
    friend: Friend,
    /// The nickname if given, else their own name.
    name: String,
    status: Status,
    availability: Availability,
    /// Their own words beside their status.
    note: Option<String>,
    /// Their servers we can join right now.
    hosting: Vec<ServerCard>,
    /// Chat messages from them not read yet.
    unread: usize,
    /// Their short friend code, to pass on.
    friend_code: String,
}

/// A conversation as the list shows it.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSummary {
    conversation: String,
    unread: usize,
    last: Option<ChatMessage>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberView {
    code: String,
    name: String,
    face: Option<String>,
    status: Status,
    me: bool,
    leader: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartyView {
    #[serde(flatten)]
    party: Party,
    members_shown: Vec<MemberView>,
    leading: bool,
    /// Who leads it if we go (we lead it now); nobody: it would end.
    next_leader: Option<String>,
    /// How many it holds.
    limit: usize,
    chat: ChatSummary,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SocialView {
    enabled: bool,
    /// Relays connected right now (0 while connecting).
    relays_connected: usize,
    relays: Vec<String>,
    /// Our full friends key (npub).
    code: String,
    /// Our short friend code, what people type to add us.
    friend_code: String,
    profile: Profile,
    share_activity: bool,
    availability: Availability,
    status_text: Option<String>,
    read_receipts: bool,
    /// Others can find us by our Minecraft name, and which name that is.
    findable_by_name: bool,
    minecraft_name: Option<String>,
    friends: Vec<FriendView>,
    incoming: Vec<FriendRequest>,
    outgoing: Vec<FriendRequest>,
    blocked: Vec<Blocked>,
    /// The groups we're in, the one last written in first.
    groups: Vec<PartyView>,
    /// The first group there was, for phones that only know of one.
    party: Option<PartyView>,
    party_chat: Option<ChatSummary>,
    invites: Vec<PartyInvite>,
    server_invites: Vec<ServerInvite>,
    /// Every conversation with messages, most recent first.
    conversations: Vec<ChatSummary>,
}

fn seen_of(social: &Social, code: &str, now: i64) -> Option<Seen> {
    social.seen().get(code).filter(|seen| now - seen.at < social::PRESENCE_TTL_MS).cloned()
}

fn summary(log: &ChatLog, conversation: &str, me: &str) -> ChatSummary {
    ChatSummary { conversation: conversation.to_string(), unread: log.unread(conversation, me), last: log.messages(conversation).last().cloned() }
}

async fn view(app: &AppHandle) -> SocialView {
    let social = app.state::<Social>();
    let connected = relays_connected(app).await;
    let me = social.my_code();
    let now = now_ms();
    let data = social.data().clone();
    let mine = profile(app, &data);
    let my_status = my_status(app, data.share_activity);
    let friend_code = social::parse_code(&me).map(|key| friend_codes::code_of(&key)).unwrap_or_default();
    let mut friends: Vec<FriendView> = social.read_chat(|log| {
        data.friends
            .iter()
            .map(|friend| {
                let seen = seen_of(&social, &friend.code, now);
                FriendView {
                    name: friend.shown_name().to_string(),
                    status: seen.as_ref().map_or(Status::Offline, |seen| seen.status.clone()),
                    availability: seen.as_ref().map_or(Availability::Online, |seen| seen.availability),
                    note: seen.as_ref().and_then(|seen| seen.note.clone()),
                    hosting: seen.map(|seen| seen.hosting).unwrap_or_default(),
                    unread: log.unread(&format!("friend:{}", friend.code), &me),
                    friend_code: social::parse_code(&friend.code).map(|key| friend_codes::code_of(&key)).unwrap_or_default(),
                    friend: friend.clone(),
                }
            })
            .collect()
    });
    // Favourites, then hosting, playing, online, and the rest by when they were last around.
    friends.sort_by_key(|view| {
        let rank = match view.status {
            _ if !view.hosting.is_empty() => 0,
            Status::Playing { .. } => 1,
            Status::Online => 2,
            Status::Offline => 3,
        };
        (!view.friend.favorite, rank, std::cmp::Reverse(view.friend.last_seen.unwrap_or(0)))
    });
    let (groups, conversations) = social.read_chat(|log| {
        let groups: Vec<PartyView> = data
            .parties
            .iter()
            .map(|party| {
                let members_shown = party
                    .members
                    .iter()
                    .map(|code| {
                        if *code == me {
                            return MemberView { code: code.clone(), name: mine.name.clone(), face: mine.face.clone(), status: my_status.clone(), me: true, leader: party.leader == me };
                        }
                        let known = data.friend(code);
                        MemberView {
                            code: code.clone(),
                            name: data.name_of(code),
                            face: known.and_then(|friend| friend.profile.face.clone()),
                            status: seen_of(&social, code, now).map_or(Status::Offline, |seen| seen.status),
                            me: false,
                            leader: party.leader == *code,
                        }
                    })
                    .collect();
                PartyView {
                    leading: party.leader == me,
                    members_shown,
                    next_leader: party.next_leader(&me).map(|code| data.name_of(code)),
                    limit: social::PARTY_LIMIT,
                    chat: summary(log, &format!("party:{}", party.id), &me),
                    party: party.clone(),
                }
            })
            .collect();
        let mut conversations: Vec<ChatSummary> = log
            .conversations
            .keys()
            .filter(|conversation| match (conversation.strip_prefix("friend:"), conversation.strip_prefix("party:")) {
                (Some(code), _) => data.is_friend(code),
                (_, Some(id)) => data.party(id).is_some(),
                _ => false,
            })
            .map(|conversation| summary(log, conversation, &me))
            .filter(|summary| summary.last.is_some())
            .collect();
        conversations.sort_by_key(|summary| std::cmp::Reverse(summary.last.as_ref().map_or(0, |last| last.at)));
        (groups, conversations)
    });
    let first = groups.first().cloned();
    let mut groups = groups;
    groups.sort_by_key(|group| std::cmp::Reverse(group.chat.last.as_ref().map_or(0, |last| last.at).max(group.party.created)));
    SocialView {
        enabled: data.enabled,
        relays_connected: connected,
        relays: data.relays.clone(),
        code: me.clone(),
        friend_code,
        profile: mine,
        share_activity: data.share_activity,
        availability: data.availability,
        status_text: data.status_text.clone(),
        read_receipts: data.read_receipts,
        findable_by_name: data.findable_by_name,
        minecraft_name: minecraft_name(app),
        friends,
        incoming: data.incoming.clone(),
        outgoing: data.outgoing.clone(),
        blocked: data.blocked.clone(),
        party_chat: first.as_ref().map(|group| group.chat.clone()),
        party: first,
        groups,
        invites: data.invites.clone(),
        server_invites: data.server_invites.clone(),
        conversations,
    }
}

// ── Commands ──

#[tauri::command]
pub async fn get_social(app: AppHandle) -> Result<SocialView, String> {
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn set_social_enabled(enabled: bool, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.enabled = enabled);
    if enabled {
        if let Err(error) = start(&app).await {
            social.change(|data| data.enabled = false);
            return Err(error);
        }
    } else {
        stop(&app).await;
    }
    Ok(view(&app).await)
}

/// The name (and skin face) friends see.
#[tauri::command]
pub async fn set_social_profile(name: String, face: Option<String>, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| {
        data.profile.name = name.trim().chars().filter(|c| !c.is_control()).take(32).collect();
        data.profile.face = face.filter(|face| face.starts_with("data:image/png;base64,") && face.len() < 4096);
    });
    announce_soon(&app);
    file_card_soon(&app);
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn set_share_activity(share: bool, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.share_activity = share);
    announce_soon(&app);
    Ok(view(&app).await)
}

/// Online, away, busy (do not disturb) or invisible.
#[tauri::command]
pub async fn set_availability(availability: Availability, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.availability = availability);
    announce_soon(&app);
    Ok(view(&app).await)
}

/// The words friends see beside your status (empty takes them away).
#[tauri::command]
pub async fn set_status_text(text: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.set_status_text(&text));
    announce_soon(&app);
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn set_read_receipts(on: bool, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.read_receipts = on);
    Ok(view(&app).await)
}

/// Who a friend code (or full key) belongs to, before sending a request.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendLookup {
    /// Their full key, what the request goes to.
    key: String,
    friend_code: String,
    name: Option<String>,
    face: Option<String>,
    /// "me", "friend", "asked" (we asked them), "asking" (they asked us), "blocked", or nothing.
    already: Option<&'static str>,
    /// Found by Minecraft name: the name, as they spell it.
    minecraft: Option<String>,
    /// Found by Minecraft name: when their Wisp last filed it (Unix milliseconds).
    seen: Option<i64>,
}

async fn look_up(app: &AppHandle, typed: &str) -> Result<FriendLookup, String> {
    let social = app.state::<Social>();
    let card: Option<FriendCard> = match friend_codes::read(typed) {
        Typed::Nothing => return Err("That isn't a friend code. They look like K7M2-9QXA-4F2P.".into()),
        Typed::ServerCode => return Err("That's a server's join code. Join it from Servers, Join with a code.".into()),
        Typed::Key(key) => {
            let known = social.data().friend(&key).map(|friend| FriendCard { key: key.clone(), name: friend.profile.name.clone(), face: friend.profile.face.clone(), at: 0 });
            Some(known.unwrap_or(FriendCard { key, name: String::new(), face: None, at: 0 }))
        }
        Typed::Short(code) => {
            let net = net(app).await.ok_or("Turn Friends on first.")?;
            let found = friend_codes::resolve(net.client(), &code).await.map_err(|error| format!("Couldn't look it up: {error}"))?;
            Some(found.ok_or(format!("Nobody has {code} yet. Check it with them: their Wisp files it when Friends is on."))?)
        }
    };
    let card = card.ok_or("That isn't a friend code.")?;
    let me = social.my_code();
    let already = social.data().already(&me, &card.key);
    let friend_code = social::parse_code(&card.key).map(|key| friend_codes::code_of(&key)).unwrap_or_default();
    Ok(FriendLookup { friend_code, name: (!card.name.is_empty()).then_some(card.name), face: card.face, key: card.key, already, minecraft: None, seen: None })
}

/// Everyone on Wisp who goes by this Minecraft name and lets themselves be found, newest first.
/// A name isn't proof (offline accounts pick any), so each comes with their friend code to check.
#[tauri::command]
pub async fn find_friends_by_name(name: String, app: AppHandle) -> Result<Vec<FriendLookup>, String> {
    let wanted = friend_names::tidy(&name).ok_or("Minecraft names are letters, numbers, spaces and underscores, up to 20.")?;
    let net = net(&app).await.ok_or("Turn Friends on first.")?;
    let cards = friend_names::resolve(net.client(), &wanted).await.map_err(|error| format!("Couldn't look it up: {error}"))?;
    let social = app.state::<Social>();
    let me = social.my_code();
    let data = social.data();
    Ok(cards
        .into_iter()
        .map(|card| FriendLookup {
            friend_code: social::parse_code(&card.key).map(|key| friend_codes::code_of(&key)).unwrap_or_default(),
            already: data.already(&me, &card.key),
            name: Some(if card.name.is_empty() { card.minecraft.clone() } else { card.name }),
            face: card.face,
            key: card.key,
            minecraft: Some(card.minecraft),
            seen: Some(card.at),
        })
        .collect())
}

/// Whether others can find us by our Minecraft name. Turning it off takes the card back.
#[tauri::command]
pub async fn set_findable_by_name(on: bool, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.findable_by_name = on);
    file_card_soon(&app);
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn look_up_friend(code: String, app: AppHandle) -> Result<FriendLookup, String> {
    look_up(&app, &code).await
}

/// Sends a friend request to a friend code or key. Someone who already asked us is accepted.
#[tauri::command]
pub async fn add_friend(code: String, note: Option<String>, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    let found = look_up(&app, &code).await?;
    match found.already {
        Some("me") => return Err("That's your own code.".into()),
        Some("friend") => return Err("You're already friends.".into()),
        Some("blocked") => return Err("You blocked them. Unblock them first (Friends, Blocked).".into()),
        Some("asking") => return accept_friend(found.key, app.clone(), social).await,
        _ => {}
    }
    let code = found.key;
    let me = social.my_code();
    social.change(|data| data.request(&code, &me, now_ms())).map_err(|error| error.to_string())?;
    if let Some(name) = found.name {
        social.change(|data| {
            if let Some(request) = data.outgoing.iter_mut().find(|request| request.code == code) {
                request.profile = Profile { name, face: found.face };
            }
        });
    }
    let mine = profile(&app, &social.data());
    let note = note.map(|note| note.trim().chars().take(200).collect::<String>()).filter(|note| !note.is_empty());
    if let Err(error) = send(&app, &code, &Message::Request { profile: mine, note }).await {
        social.change(|data| data.outgoing.retain(|request| request.code != code));
        return Err(error);
    }
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn accept_friend(code: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    let friend = social.change(|data| data.accept(&code, now_ms())).ok_or("That request is gone.")?;
    let mine = profile(&app, &social.data());
    send(&app, &code, &Message::Accept { profile: mine }).await?;
    note_in_chat(&app, &format!("friend:{code}"), &code, &format!("You and {} are friends now. Say hi!", friend.profile.name), ChatKind::Notice);
    notifications::settle(&app, |action| matches!(action, Action::AcceptFriend { code: done } | Action::DeclineFriend { code: done } if *done == code));
    announce_soon(&app);
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn decline_friend(code: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.decline(&code));
    notifications::settle(&app, |action| matches!(action, Action::AcceptFriend { code: done } | Action::DeclineFriend { code: done } if *done == code));
    Ok(view(&app).await)
}

/// Removes a friend, or takes back a request we sent.
#[tauri::command]
pub async fn remove_friend(code: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.remove(&code));
    social.seen().remove(&code);
    social.chat(|log| log.forget(&format!("friend:{code}")));
    server_chat::friend_gone(&app, &code, true);
    let _ = send(&app, &code, &Message::Remove).await;
    Ok(view(&app).await)
}

/// Blocks someone: no longer friends, and nothing they send gets through.
#[tauri::command]
pub async fn block_friend(code: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    let was_friend = social.change(|data| data.block(&code, now_ms()));
    social.seen().remove(&code);
    social.chat(|log| log.forget(&format!("friend:{code}")));
    server_chat::friend_gone(&app, &code, true);
    notifications::settle(&app, |action| matches!(action, Action::AcceptFriend { code: done } | Action::DeclineFriend { code: done } if *done == code));
    if was_friend {
        let _ = send(&app, &code, &Message::Remove).await;
    }
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn unblock_friend(code: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.unblock(&code));
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn set_friend_nickname(code: String, nickname: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.set_nickname(&code, &nickname)).then_some(()).ok_or("They aren't your friend anymore.")?;
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn set_friend_favorite(code: String, favorite: bool, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.set_favorite(&code, favorite));
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn set_friend_muted(code: String, muted: bool, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.set_muted(&code, muted));
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn create_party(name: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    let me = social.my_code();
    social.change(|data| data.create_party(&name, &me, now_ms()));
    Ok(view(&app).await)
}

/// Asks a friend to a group (older phones don't say which: they know of one).
#[tauri::command]
pub async fn invite_to_party(code: String, party_id: Option<String>, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    let me = social.my_code();
    let name = my_name(&app);
    let party = social.change(|data| data.ask_in(party_id.as_deref(), &code, &me, &name))?;
    send(&app, &code, &Message::PartyInvite { party: party.clone() }).await?;
    // So everyone in it lets them in, whoever's around when they say yes.
    send_all(&app, &party.others(&me), &Message::PartyAsked { party_id: party.id.clone(), code: code.clone() }).await;
    note_in_chat(&app, &format!("friend:{code}"), &me, &format!("Invited them to {}", party.name), ChatKind::PartyInvite { party_id: party.id, party_name: party.name });
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn join_party(party_id: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    let me = social.my_code();
    let invite = social.data().invites.iter().find(|invite| invite.party.id == party_id).cloned();
    let party = social.change(|data| data.join(&party_id, &me)).ok_or("That invite is gone.")?;
    let join = Message::PartyJoin { party_id: party_id.clone(), name: Some(my_name(&app)), able: true };
    if send_all(&app, &party.others(&me), &join).await == 0 {
        // Nobody knows: the invite's still there to try again.
        social.change(|data| {
            data.parties.retain(|known| known.id != party_id);
            data.invites.extend(invite);
        });
        return Err("Couldn't reach the relays. Try again in a moment.".into());
    }
    notifications::settle(&app, |action| matches!(action, Action::JoinParty { party_id: done } if *done == party_id));
    Ok(view(&app).await)
}

/// A group's name, picture, and whether everyone in it can bring friends (we lead it).
#[tauri::command]
pub async fn edit_party(party_id: String, name: String, picture: Option<String>, open: bool, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    let me = social.my_code();
    let before = social.data().parties.clone();
    social.change(|data| data.edit_party(&party_id, &me, &name, picture, open))?;
    note_news(&app, &before);
    share_party(&app, &party_id).await;
    Ok(view(&app).await)
}

/// Takes someone out of a group we lead.
#[tauri::command]
pub async fn put_out_of_party(party_id: String, code: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    let me = social.my_code();
    let before = social.data().parties.clone();
    social.change(|data| data.put_out(&party_id, &code, &me))?;
    note_news(&app, &before);
    share_party(&app, &party_id).await;
    let party = social.data().party(&party_id).cloned();
    if let Some(party) = party {
        let _ = send(&app, &code, &Message::PartyUpdate { party }).await;
    }
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn decline_party(party_id: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.invites.retain(|invite| invite.party.id != party_id));
    notifications::settle(&app, |action| matches!(action, Action::JoinParty { party_id: done } if *done == party_id));
    Ok(view(&app).await)
}

/// Leaves a group. One we led goes on with someone else in front, if anyone's Wisp can.
#[tauri::command]
pub async fn leave_party(party_id: Option<String>, app: AppHandle) -> Result<SocialView, String> {
    let social = app.state::<Social>();
    let me = social.my_code();
    let name = my_name(&app);
    if let Some(leaving) = social.change(|data| data.leave_party(party_id.as_deref(), &me, &name)) {
        social.chat(|log| log.forget(&format!("party:{}", leaving.party.id)));
        send_all(&app, &leaving.to, &leaving.message).await;
    }
    Ok(view(&app).await)
}

#[tauri::command]
pub async fn decline_server_invite(from: String, server_id: String, app: AppHandle, social: State<'_, Social>) -> Result<SocialView, String> {
    social.change(|data| data.server_invites.retain(|invite| !(invite.from == from && invite.server.id == server_id)));
    notifications::settle(&app, |action| matches!(action, Action::JoinServer { code, server_id: done } if *code == from && *done == server_id));
    Ok(view(&app).await)
}

/// Notes a server invite we sent in the conversation with that friend.
pub(crate) fn note_server_invite(app: &AppHandle, code: &str, server: ServerCard) {
    let me = app.state::<Social>().my_code();
    let text = format!("Invited them to {}", server.name);
    note_in_chat(app, &format!("friend:{code}"), &me, &text, ChatKind::ServerInvite { server });
}

/// Who a conversation goes to: a friend, or everyone else in one of our groups.
fn recipients(social: &Social, conversation: &str, me: &str) -> Result<(Vec<String>, Option<String>), String> {
    if let Some(code) = conversation.strip_prefix("friend:") {
        if !social.data().is_friend(code) {
            return Err("You aren't friends with them anymore.".into());
        }
        return Ok((vec![code.to_string()], None));
    }
    if let Some(party_id) = conversation.strip_prefix("party:") {
        let data = social.data();
        let party = data.party(party_id).ok_or("You aren't in that group anymore.")?;
        return Ok((party.others(me).into_iter().filter(|member| !data.is_blocked(member)).collect(), Some(party.id.clone())));
    }
    Err("There's no such conversation.".into())
}

/// Marks a conversation read, and tells whoever wrote that their messages were seen.
pub(crate) fn read_conversation(app: &AppHandle, conversation: &str) {
    let social = app.state::<Social>();
    let me = social.my_code();
    let unread: Vec<(String, String)> = social.read_chat(|log| log.unread_messages(conversation, &me).map(|message| (message.from.clone(), message.id.clone())).collect());
    social.chat(|log| log.mark_read(conversation, now_ms()));
    notifications::read_for(app, &Target::Conversation { conversation: conversation.to_string() });
    if unread.is_empty() {
        return;
    }
    // The friends list's unread counts follow.
    changed(app);
    if !social.data().read_receipts {
        return;
    }
    let mut by_sender: HashMap<String, Vec<String>> = HashMap::new();
    for (from, id) in unread {
        by_sender.entry(from).or_default().push(id);
    }
    let party_id = conversation.strip_prefix("party:").map(str::to_string);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for (from, ids) in by_sender {
            let _ = send(&app, &from, &Message::Receipt { ids, party_id: party_id.clone(), read: true }).await;
        }
    });
}

/// A conversation's messages: a friend's or a group's, or a server's (which carry a little more).
#[derive(Serialize)]
#[serde(untagged)]
pub enum Messages {
    Friends(Vec<ChatMessage>),
    Server(Vec<server_chat::ServerMessage>),
}

/// Whether a conversation is a Minecraft server's chat (see server_chat).
fn is_server(conversation: &str) -> bool {
    wisp_core::server_chat::Place::parse(conversation).is_some()
}

/// A conversation's messages, oldest first. Reading it marks it read.
#[tauri::command]
pub async fn get_chat(conversation: String, app: AppHandle, social: State<'_, Social>) -> Result<Messages, String> {
    if is_server(&conversation) {
        server_chat::read(&app, &conversation);
        return Ok(Messages::Server(server_chat::messages(&app, &conversation)));
    }
    read_conversation(&app, &conversation);
    Ok(Messages::Friends(social.read_chat(|log| log.messages(&conversation).to_vec())))
}

/// The conversation on screen (none when the player looks elsewhere): its messages count as read
/// as they arrive, and don't pop up.
#[tauri::command]
pub async fn set_open_conversation(conversation: Option<String>, app: AppHandle) -> Result<(), String> {
    notifications::set_viewing(&app, conversation.clone());
    // A friend's server passes its chat on quicker while it's on screen.
    server_chat::look_soon(&app);
    match conversation {
        Some(conversation) if is_server(&conversation) => server_chat::read(&app, &conversation),
        Some(conversation) => read_conversation(&app, &conversation),
        None => {}
    }
    Ok(())
}

/// Sends a message. It shows at once as sending; its ticks move as it reaches the relays and
/// then them.
#[tauri::command]
pub async fn send_chat(conversation: String, text: String, reply_to: Option<String>, app: AppHandle, social: State<'_, Social>) -> Result<Messages, String> {
    if is_server(&conversation) {
        return server_chat::send(&app, &conversation, &text).await.map(Messages::Server);
    }
    let text = social::clean_chat(&text);
    if text.is_empty() {
        return Err("Write something first.".into());
    }
    let me = social.my_code();
    recipients(&social, &conversation, &me)?;
    if net(&app).await.is_none() {
        return Err("Friends is off.".into());
    }
    let now = now_ms();
    let message = ChatMessage { reply_to, ..ChatMessage::outgoing(wisp_core::journal::new_id(now), &me, &text, now) };
    let messages = social.chat(|log| {
        log.add(&conversation, message.clone());
        log.mark_read(&conversation, now);
        log.messages(&conversation).to_vec()
    });
    social.typing_sent.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&conversation);
    let app = app.clone();
    tauri::async_runtime::spawn(async move { deliver(&app, &conversation, &message).await });
    Ok(Messages::Friends(messages))
}

/// Sends one of our messages that didn't go, again.
#[tauri::command]
pub async fn retry_chat(conversation: String, id: String, app: AppHandle, social: State<'_, Social>) -> Result<Messages, String> {
    if is_server(&conversation) {
        return server_chat::retry(&app, &conversation, &id).map(Messages::Server);
    }
    let message = social.read_chat(|log| log.get(&conversation, &id).cloned()).ok_or("That message is gone.")?;
    social.chat(|log| log.set_delivery(&conversation, &id, Delivery::Sending));
    let messages = social.read_chat(|log| log.messages(&conversation).to_vec());
    let app = app.clone();
    tauri::async_runtime::spawn(async move { deliver(&app, &conversation, &message).await });
    Ok(Messages::Friends(messages))
}

/// Takes one of our messages out of the conversation here (it isn't taken back from them).
#[tauri::command]
pub async fn delete_chat_message(conversation: String, id: String, app: AppHandle, social: State<'_, Social>) -> Result<Messages, String> {
    if is_server(&conversation) {
        return server_chat::delete(&app, &conversation, &id).map(Messages::Server);
    }
    let me = social.my_code();
    let ours = social.read_chat(|log| log.get(&conversation, &id).is_some_and(|message| message.from == me));
    if !ours {
        return Err("Only your own messages can be deleted.".into());
    }
    Ok(Messages::Friends(social.chat(|log| {
        log.delete(&conversation, &id);
        log.messages(&conversation).to_vec()
    })))
}

/// Tells whoever's in the conversation that we're writing (at most every few seconds).
#[tauri::command]
pub async fn send_typing(conversation: String, app: AppHandle, social: State<'_, Social>) -> Result<(), String> {
    if is_server(&conversation) {
        return Ok(());
    }
    let now = now_ms();
    {
        let mut sent = social.typing_sent.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if sent.get(&conversation).is_some_and(|at| now - at < TYPING_EVERY_MS) {
            return Ok(());
        }
        sent.insert(conversation.clone(), now);
    }
    let me = social.my_code();
    let (to, party_id) = recipients(&social, &conversation, &me)?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for code in to {
            let _ = send(&app, &code, &Message::Typing { party_id: party_id.clone() }).await;
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_says_who_wrote_and_where() {
        let mut data = SocialData::default();
        data.friends.push(Friend::new("fox", Profile { name: "MapleFox".into(), face: None }, 1, None));
        assert_eq!(headline(&data, "friend:fox", "fox", "hi"), ("MapleFox".into(), "hi".into()));
        assert_eq!(headline(&data, "party:p", "fox", "hi"), ("Group".into(), "MapleFox: hi".into()));
        let id = data.create_party("Lantern crew", "fox", 1).id;
        data.create_party("Another", "fox", 2);
        assert_eq!(headline(&data, &format!("party:{id}"), "fox", "hi"), ("Lantern crew".into(), "MapleFox: hi".into()));
    }
}
