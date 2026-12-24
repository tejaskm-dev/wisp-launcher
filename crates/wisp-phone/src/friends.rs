//! Friends on the phone, for one linked computer (`accounts.rs` has them all). The phone is the same
//! player as that computer: it has the same friends key, so it gets what friends send and can write to them while the computer is off.
//! While the computer is on, the computer's word counts: who's a friend, who's in the party, and
//! what was said there is taken over from it, and what's said here is told to it.
//!
//! One account can be the phone's own, without a computer (`own.rs`).

mod own;
mod servers;

use std::collections::HashMap;
use std::sync::{Arc, Mutex as SyncMutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::Mutex;
use wisp_core::companion::{Happened, Phone};
use wisp_core::friend_codes;
use wisp_core::server_chat::follow::{Answer, LOOK_EVERY};
use wisp_core::server_chat::store::ServerChats;
use wisp_core::social::{self, Applied, Availability, ChatKind, ChatLog, ChatMessage, ChatStore, ClientNotification, Delivery, Message, Net, ServerCard, SocialData, SocialStore, Status, StreamExt as _};

use crate::{Tell, reachable};

const TYPING_EVERY: Duration = Duration::from_secs(3);
/// Something said here that the computer still has to hear, at most.
const OWED: usize = 300;
/// A message that didn't go is sent again by itself, for as long as it still makes sense.
const RESEND_AFTER_MS: i64 = 20_000;
const RESEND_WITHIN_MS: i64 = 24 * 60 * 60 * 1000;
const RESEND_EVERY: Duration = Duration::from_secs(20);

struct Seen {
    status: Status,
    availability: Availability,
    note: Option<String>,
    hosting: Vec<ServerCard>,
    at: i64,
}

struct Inner {
    dir: std::path::PathBuf,
    tell: Tell,
    /// The phone, and the computer this account is on.
    phone: std::sync::OnceLock<(Phone, String)>,
    /// Where an account from before there were several may still be, for whoever has its key.
    old: Option<std::path::PathBuf>,
    store: SocialStore,
    data: SyncMutex<SocialData>,
    chat_store: ChatStore,
    chat: SyncMutex<ChatLog>,
    net: Mutex<Option<(Arc<Net>, tokio::task::JoinHandle<()>)>>,
    seen: SyncMutex<HashMap<String, Seen>>,
    viewing: SyncMutex<Option<String>>,
    typed: SyncMutex<Option<(String, Instant)>>,
    /// A pull is on its way (one at a time; asks meanwhile count as one more).
    pulling: SyncMutex<(bool, bool)>,
    owed: SyncMutex<Vec<(String, ChatMessage)>>,
    awake: std::sync::atomic::AtomicBool,
    /// This account is the phone's own.
    own: Option<own::Own>,
}

#[derive(Clone)]
pub struct Friends(Arc<Inner>);

fn lock<T>(mutex: &SyncMutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// The Friends page where it's off. `known`: it was on once.
pub fn off(known: bool) -> Value {
    json!({ "enabled": false, "known": known, "friends": [], "incoming": [], "invites": [], "serverChats": [], "conversations": [], "throughComputer": false })
}

/// How a conversation stands here.
fn summary(log: &ChatLog, conversation: &str, me: &str) -> Value {
    json!({ "conversation": conversation, "unread": log.unread(conversation, me), "last": log.messages(conversation).last() })
}

/// The computer's view can be a moment behind: a message that just arrived here is shown, and what
/// was read here counts as read. Returns the conversations the computer still has to hear about.
fn catch_up(view: &mut Value, log: &ChatLog, me: &str, now: i64) -> Vec<String> {
    let mut read = Vec::new();
    let mut settle = |theirs: &mut Value| {
        let Some(conversation) = theirs["conversation"].as_str().map(str::to_string) else {
            return;
        };
        let Some(ours) = log.messages(&conversation).last() else {
            return;
        };
        let same = theirs["last"]["id"].as_str() == Some(ours.id.as_str());
        // Only just now: an older one that's missing there was deleted there.
        if !same && ours.at > theirs["last"]["at"].as_i64().unwrap_or(0) && now - ours.at < 60_000 {
            *theirs = summary(log, &conversation, me);
        } else if same && theirs["unread"].as_u64().unwrap_or(0) > 0 && log.unread(&conversation, me) == 0 {
            theirs["unread"] = json!(0);
            read.push(conversation);
        }
    };
    if let Some(chats) = view["conversations"].as_array_mut() {
        chats.iter_mut().for_each(&mut settle);
    }
    if view["partyChat"].is_object() {
        settle(&mut view["partyChat"]);
    }
    if let Some(groups) = view["groups"].as_array_mut() {
        groups.iter_mut().for_each(|group| settle(&mut group["chat"]));
    }
    read
}

/// Whether a chat was read here while the computer couldn't be told: it still has `me`'s messages
/// unread past `read`, and all of them were read here.
fn read_only_here(log: &ChatLog, conversation: &str, me: &str, read: i64) -> bool {
    log.unread(conversation, me) == 0 && log.messages(conversation).iter().any(|message| message.from != me && message.kind != ChatKind::Notice && message.at > read)
}

/// One of `me`'s messages that no relay took (or that was still going when the app closed).
fn unsent(message: &ChatMessage, me: &str) -> bool {
    message.from == me && matches!(message.delivery, Some(Delivery::Failed | Delivery::Sending))
}

fn is_server(conversation: &str) -> bool {
    wisp_core::server_chat::Place::parse(conversation).is_some()
}

fn owed_in(dir: &std::path::Path) -> Vec<(String, ChatMessage)> {
    std::fs::read(dir.join("owed.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

impl Friends {
    pub fn new(dir: &std::path::Path, old: Option<std::path::PathBuf>, tell: Tell) -> Self {
        Self::open(dir, old, tell, None)
    }

    /// The phone's own account.
    pub fn new_own(dir: &std::path::Path, tell: Tell) -> Self {
        let own = own::Own::default();
        *lock(&own.servers.chats) = ServerChats::open(dir);
        Self::open(dir, None, tell, Some(own))
    }

    fn open(dir: &std::path::Path, old: Option<std::path::PathBuf>, tell: Tell, own: Option<own::Own>) -> Self {
        let dir = dir.to_path_buf();
        let store = SocialStore::new(dir.join("social"));
        let chat_store = ChatStore::new(dir.join("social"));
        let owed = owed_in(&dir);
        Self(Arc::new(Inner {
            tell,
            phone: std::sync::OnceLock::new(),
            old,
            data: SyncMutex::new(store.load()),
            store,
            chat: SyncMutex::new(chat_store.load()),
            chat_store,
            net: Mutex::new(None),
            seen: SyncMutex::default(),
            viewing: SyncMutex::default(),
            typed: SyncMutex::default(),
            pulling: SyncMutex::default(),
            owed: SyncMutex::new(owed),
            awake: std::sync::atomic::AtomicBool::new(false),
            own,
            dir,
        }))
    }

    pub fn know(&self, phone: Phone, computer: &str) {
        let _ = self.0.phone.set((phone, computer.to_string()));
    }

    /// The computer to ask, while it can be reached.
    fn computer(&self) -> Option<(Phone, String)> {
        self.0.phone.get().filter(|(phone, id)| reachable(phone, id)).cloned()
    }

    /// Whether its computer has Friends on, as far as is known.
    pub fn on(&self) -> bool {
        lock(&self.0.data).enabled
    }

    pub fn is_awake(&self) -> bool {
        self.0.awake.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The account in a few words, for picking one: who it is, and how much waits there.
    pub fn card(&self) -> Value {
        let me = self.me();
        let there = self.unread_there();
        let data = lock(&self.0.data);
        let waiting = me.as_deref().map_or(0, |me| {
            let log = lock(&self.0.chat);
            let quiet = |conversation: &str| conversation.strip_prefix("friend:").and_then(|code| data.friend(code)).is_some_and(|friend| friend.muted);
            let unread: usize = log.conversations.keys().filter(|conversation| !quiet(conversation)).map(|conversation| log.unread(conversation, me)).sum();
            unread + there + data.incoming.len() + data.invites.len()
        });
        json!({ "enabled": me.is_some(), "known": data.secret.is_some(), "name": data.profile.name, "face": data.profile.face, "waiting": waiting })
    }

    fn changed(&self) {
        (self.0.tell)(json!({ "name": "friends", "payload": null }));
    }

    fn chat_changed(&self, conversation: &str) {
        (self.0.tell)(json!({ "name": "chat", "payload": conversation }));
    }

    fn change<T>(&self, change: impl FnOnce(&mut SocialData) -> T) -> T {
        let mut data = lock(&self.0.data);
        let result = change(&mut data);
        let _ = self.0.store.save(&data);
        result
    }

    fn change_chat<T>(&self, change: impl FnOnce(&mut ChatLog) -> T) -> T {
        let mut log = lock(&self.0.chat);
        let result = change(&mut log);
        let _ = self.0.chat_store.save(&log);
        result
    }

    fn me(&self) -> Option<String> {
        let mut data = lock(&self.0.data);
        (data.enabled && data.secret.is_some()).then(|| social::code_of(&data.keys().public_key()))
    }

    fn owe(&self, change: impl FnOnce(&mut Vec<(String, ChatMessage)>)) {
        let mut owed = lock(&self.0.owed);
        change(&mut owed);
        let extra = owed.len().saturating_sub(OWED);
        owed.drain(..extra);
        let _ = serde_json::to_vec(&*owed).map(|bytes| std::fs::write(self.0.dir.join("owed.json"), bytes));
    }

    // ── With the computer ──

    /// Something happened on its computer (or how it's reached changed).
    pub fn heard(&self, happened: &Happened) {
        let matters = match happened.name.as_str() {
            "way" => matches!(happened.payload.as_str(), Some("direct" | "relayed")),
            "social" | "chat" | "missed" => true,
            _ => false,
        };
        if matters {
            self.pull_soon();
        }
    }

    fn pull_soon(&self) {
        {
            let mut pulling = lock(&self.0.pulling);
            if pulling.0 {
                pulling.1 = true;
                return;
            }
            *pulling = (true, false);
        }
        let friends = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                friends.pull().await;
                let mut pulling = lock(&friends.0.pulling);
                if !pulling.1 {
                    pulling.0 = false;
                    return;
                }
                pulling.1 = false;
            }
        });
    }

    /// Takes over what the computer knows, and tells it what was said here.
    async fn pull(&self) {
        let Some((phone, computer)) = self.computer() else {
            return;
        };
        let latest = lock(&self.0.chat).conversations.values().flatten().map(|message| message.at).max().unwrap_or(0);
        // A little before the last one here: what others said meanwhile may be older than it.
        let since = (latest - 3 * 24 * 60 * 60 * 1000).max(0);
        let Ok(found) = phone.call(&computer, "companion_friends", json!({ "since": since })).await else {
            return;
        };
        if found["enabled"] != true {
            self.change(|data| data.enabled = false);
            self.changed();
            return;
        }
        let Ok(theirs) = serde_json::from_value::<SocialData>(found["data"].clone()).map(SocialData::settled) else {
            return;
        };
        self.take_over(&theirs);
        let new_key = {
            let known = lock(&self.0.data).secret.clone();
            known.is_some() && known != theirs.secret
        };
        if new_key {
            // It was said as someone else.
            self.owe(Vec::clear);
        }
        self.change(|data| {
            // What arrived here stays handled here.
            let seen = std::mem::take(&mut data.seen);
            *data = theirs;
            data.seen = if new_key { Vec::new() } else { seen };
        });
        if new_key {
            if let Some((net, listening)) = self.0.net.lock().await.take() {
                listening.abort();
                net.shutdown().await;
            }
        }
        let me = self.me().unwrap_or_default();
        let read_here = self.change_chat(|log| {
            let mut read_here = Vec::new();
            if new_key {
                *log = ChatLog::default();
            }
            for chat in found["chats"].as_array().into_iter().flatten() {
                let (Some(conversation), Ok(messages)) = (chat["conversation"].as_str(), serde_json::from_value::<Vec<ChatMessage>>(chat["messages"].clone())) else {
                    continue;
                };
                for message in messages {
                    let known = log.conversations.get_mut(conversation).and_then(|known| known.iter_mut().find(|known| known.id == message.id));
                    match known {
                        Some(known) => {
                            known.delivery = message.delivery.or(known.delivery);
                            for code in message.delivered_to {
                                if !known.delivered_to.contains(&code) {
                                    known.delivered_to.push(code);
                                }
                            }
                            for code in message.read_by {
                                if !known.read_by.contains(&code) {
                                    known.read_by.push(code);
                                }
                            }
                        }
                        None => drop(log.add(conversation, message)),
                    }
                }
                let read = chat["read"].as_i64().unwrap_or(0);
                let ours = log.read.entry(conversation.to_string()).or_insert(0);
                *ours = (*ours).max(read);
                if read_only_here(log, conversation, &me, read) {
                    read_here.push(conversation.to_string());
                }
            }
            read_here
        });
        for conversation in read_here {
            let _ = phone.call(&computer, "companion_read", json!({ "conversation": conversation })).await;
        }
        let owed = lock(&self.0.owed).clone();
        for (conversation, message) in owed {
            let told = phone.call(&computer, "companion_said", json!({ "conversation": conversation, "message": message })).await;
            // It said no: they aren't friends any more, say. Asking again wouldn't change that.
            if told.is_ok() || told.is_err_and(|error| matches!(error, wisp_core::companion::CompanionError::Told(_))) {
                self.owe(|owed| owed.retain(|(_, known)| known.id != message.id));
            }
        }
        self.connect().await;
        self.changed();
        (self.0.tell)(json!({ "name": "chats", "payload": null }));
    }

    /// The account from before there were several, when it turns out to be this one.
    pub fn take_over(&self, theirs: &SocialData) {
        let Some(old) = self.0.old.as_ref().filter(|old| theirs.secret.is_some() && lock(&self.0.data).secret.is_none() && old.join("social").exists()) else {
            return;
        };
        if SocialStore::new(old.join("social")).load().secret != theirs.secret {
            return;
        }
        crate::accounts::take_over(old, &self.0.dir);
        *lock(&self.0.data) = self.0.store.load();
        *lock(&self.0.chat) = self.0.chat_store.load();
        *lock(&self.0.owed) = owed_in(&self.0.dir);
    }

    // ── By itself ──

    pub async fn wake(&self) {
        self.0.awake.store(true, std::sync::atomic::Ordering::SeqCst);
        let friends = self.clone();
        tokio::spawn(async move { friends.connect().await });
    }

    pub async fn sleep(&self) {
        self.0.awake.store(false, std::sync::atomic::Ordering::SeqCst);
        self.goodbye().await;
        if self.is_awake() {
            // It was opened again before the goodbyes were out.
            let friends = self.clone();
            tokio::spawn(async move { friends.greet(true).await });
            return;
        }
        if let Some((net, listening)) = self.0.net.lock().await.take() {
            listening.abort();
            net.shutdown().await;
        }
    }

    /// Someone else is on screen: this one leaves once what it was sending has gone.
    pub async fn rest(&self) {
        self.0.awake.store(false, std::sync::atomic::Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(8);
        while Instant::now() < until && self.me().is_some_and(|me| self.is_sending(&me)) {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        // Picked again meanwhile.
        if !self.0.awake.load(std::sync::atomic::Ordering::SeqCst) {
            self.sleep().await;
        }
    }

    fn is_sending(&self, me: &str) -> bool {
        let now = now_ms();
        lock(&self.0.chat).undelivered(me).iter().any(|(_, message)| message.delivery == Some(Delivery::Sending) && now - message.at < 15_000)
    }

    /// Its computer isn't linked any more: this phone isn't that player any more either.
    pub async fn forget(&self) {
        self.sleep().await;
        self.change(|data| *data = SocialData::default());
        self.change_chat(|log| *log = ChatLog::default());
        self.owe(Vec::clear);
        self.changed();
    }

    async fn connect(&self) {
        if self.me().is_none() || !self.0.awake.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let mut slot = self.0.net.lock().await;
        if slot.is_some() {
            return;
        }
        let (keys, relays) = {
            let mut data = lock(&self.0.data);
            (data.keys(), social::settled_relays(&data.relays))
        };
        // (A computer's own Wisp says what it knows, and sees to its groups itself.)
        let renewed = if self.is_own() { self.me().map(|me| self.change(|data| data.renew_parties(&me))).unwrap_or_default() } else { Vec::new() };
        let Ok((net, mut arriving)) = Net::connect(keys.clone(), &relays).await else {
            return;
        };
        let friends = self.clone();
        let listening = tokio::spawn(async move {
            let mut resend = tokio::time::interval(RESEND_EVERY);
            let mut resending: Option<tokio::task::JoinHandle<()>> = None;
            let own = friends.is_own();
            let mut look = tokio::time::interval(LOOK_EVERY);
            // A moment for the relays to settle before the first hello.
            let mut beat = tokio::time::interval_at(tokio::time::Instant::now() + Duration::from_secs(1), social::PRESENCE_EVERY);
            let mut hello = true;
            loop {
                tokio::select! {
                    arrived = arriving.next() => match arrived {
                        Some(ClientNotification::Event { event, .. }) => {
                            if let Some(received) = social::unwrap(&keys, &event) {
                                friends.arrived(received).await;
                            }
                        }
                        Some(_) => {}
                        None => return,
                    },
                    _ = resend.tick() => {
                        if resending.as_ref().is_none_or(|going| going.is_finished()) {
                            let friends = friends.clone();
                            resending = Some(tokio::spawn(async move { friends.resend().await }));
                        }
                    }
                    _ = look.tick(), if own => {
                        let friends = friends.clone();
                        tokio::spawn(async move { friends.look_over().await });
                    }
                    _ = beat.tick(), if own => {
                        let friends = friends.clone();
                        tokio::spawn(async move { friends.beat(hello).await });
                        hello = false;
                    }
                }
            }
        });
        *slot = Some((Arc::new(net), listening));
        drop(slot);
        // The computer greets everyone when it's on.
        let friends = self.clone();
        tokio::spawn(async move {
            for id in renewed {
                friends.share_party(&id).await;
            }
            tokio::time::sleep(Duration::from_secs(6)).await;
            if !friends.is_own() && friends.computer().is_none() {
                friends.greet(true).await;
            }
        });
        self.changed();
    }

    /// That we're on. Someone invisible is sent as offline.
    fn presence(&self, hello: bool) -> Message {
        let data = lock(&self.0.data);
        let profile = data.profile.clone();
        if data.availability == Availability::Invisible {
            return Message::Presence { profile, status: Status::Offline, hosting: Vec::new(), hello, availability: Availability::Online, note: None, sent: Some(now_ms()), groups: data.several };
        }
        Message::Presence { profile, status: Status::Online, hosting: Vec::new(), hello, availability: data.availability, note: data.status_text.clone(), sent: Some(now_ms()), groups: data.several }
    }

    async fn greet(&self, hello: bool) {
        let message = self.presence(hello);
        let codes: Vec<String> = lock(&self.0.data).friends.iter().map(|friend| friend.code.clone()).collect();
        for code in codes {
            self.send(&code, &message).await;
        }
    }

    async fn send(&self, code: &str, message: &Message) -> bool {
        let net = self.0.net.lock().await.as_ref().map(|(net, _)| net.clone());
        let (Some(net), Ok(to)) = (net, social::parse_code(code)) else {
            return false;
        };
        net.send(&to, message).await.is_ok()
    }

    async fn arrived(&self, received: social::Received) {
        let Some(me) = self.me() else {
            return;
        };
        let from = social::code_of(&received.from);
        let now = now_ms();
        let at = received.at.min(now);
        if matches!(received.message, Message::Typing { .. }) && now - at > 15_000 {
            return;
        }
        // A server's chat goes through the computer that's on it, where there is one.
        let server_chat = received.message.is_server_chat();
        if server_chat && !self.is_own() {
            return;
        }
        let hosting = match &received.message {
            Message::Presence { hosting, .. } => hosting.clone(),
            _ => Vec::new(),
        };
        let is_presence = matches!(received.message, Message::Presence { .. });
        let message_id = received.id.clone();
        let groups = lock(&self.0.data).parties.clone();
        let applied = if server_chat {
            // Nothing about it is kept there, and there's a lot of it.
            lock(&self.0.data).apply(&received.id, &from, &me, received.message, now)
        } else {
            self.change(|data| data.apply(&received.id, &from, &me, received.message, if is_presence { at } else { now }))
        };
        if self.is_own() {
            self.note_news(&groups, &me);
            let (friends, applied) = (self.clone(), applied.clone());
            tokio::spawn(async move { friends.see_to(&applied).await });
        }
        match applied {
            Applied::Nothing => return,
            Applied::Presence { code, status, hello, availability, note } => {
                let old = lock(&self.0.seen).get(&code).is_some_and(|seen| seen.at > at);
                if !old {
                    lock(&self.0.seen).insert(code.clone(), Seen { status, availability, note, hosting, at });
                }
                if hello && now - at < 60_000 && self.computer().is_none() {
                    let friends = self.clone();
                    tokio::spawn(async move { friends.send(&code, &friends.presence(false)).await });
                }
            }
            Applied::BecameFriends { code, reply, .. } => {
                if reply && self.computer().is_none() {
                    let message = Message::Accept { profile: lock(&self.0.data).profile.clone() };
                    self.send(&code, &message).await;
                }
            }
            Applied::Chat { from, conversation, text, id, reply_to, sent } => {
                let id = id.unwrap_or(message_id);
                let message = ChatMessage { reply_to, ..ChatMessage::new(id.clone(), &from, &text, social::chat_time(at, sent)) };
                let viewing = lock(&self.0.viewing).as_deref() == Some(conversation.as_str());
                let new = self.change_chat(|log| {
                    let new = log.add(&conversation, message);
                    if new && viewing {
                        log.mark_read(&conversation, now_ms());
                    }
                    new
                });
                if !new {
                    return;
                }
                self.chat_changed(&conversation);
                let read = viewing && lock(&self.0.data).read_receipts;
                let party_id = conversation.strip_prefix("party:").map(str::to_string);
                let friends = self.clone();
                let to = from.clone();
                tokio::spawn(async move { friends.send(&to, &Message::Receipt { ids: vec![id], party_id, read }).await });
                if !viewing && now - at < 120_000 {
                    let name = lock(&self.0.data).name_of(&from);
                    (self.0.tell)(json!({ "name": "said", "payload": { "conversation": conversation, "from": from, "name": name, "text": text } }));
                }
            }
            Applied::Receipt { from, conversation, ids, read } => {
                if self.change_chat(|log| log.receipt(&conversation, &ids, &from, read)) > 0 {
                    self.chat_changed(&conversation);
                }
                return;
            }
            Applied::Typing { from, conversation } => {
                let name = lock(&self.0.data).name_of(&from);
                (self.0.tell)(json!({ "name": "typing", "payload": { "conversation": conversation, "from": from, "name": name } }));
                return;
            }
            Applied::ServerChatArrived { from, server_id, lines, player, refused, quiet, proof } => {
                return self.there_was_said(&from, &server_id, lines, Answer { player, refused, quiet, proof });
            }
            Applied::ServerChatAnswered { from, server_id, id, line, error } => return self.they_answered(&from, &server_id, &id, line, error),
            _ => {}
        }
        self.changed();
    }

    // ── What the screens ask ──

    /// The Friends page: the computer's own view while it's there, else what's known here.
    pub async fn view(&self) -> Result<Value, String> {
        if let Some((phone, computer)) = self.computer() {
            let (view, servers) = tokio::join!(phone.call(&computer, "get_social", json!({})), phone.call(&computer, "get_server_chats", json!({})));
            if let Ok(mut view) = view {
                view["serverChats"] = servers.unwrap_or(json!([]));
                view["throughComputer"] = json!(true);
                let read = self.me().map(|me| catch_up(&mut view, &lock(&self.0.chat), &me, now_ms())).unwrap_or_default();
                if !read.is_empty() {
                    tokio::spawn(async move {
                        for conversation in read {
                            let _ = phone.call(&computer, "companion_read", json!({ "conversation": conversation })).await;
                        }
                    });
                }
                return Ok(view);
            }
        }
        Ok(self.own_view())
    }

    /// What's known here, without asking the computer.
    pub fn own_view(&self) -> Value {
        let Some(me) = self.me() else {
            return off(lock(&self.0.data).secret.is_some());
        };
        let server_chats = self.server_chats();
        let data = lock(&self.0.data).clone();
        let seen = lock(&self.0.seen);
        let log = lock(&self.0.chat);
        let now = now_ms();
        let seen_of = |code: &str| seen.get(code).filter(|seen| now - seen.at < social::PRESENCE_TTL_MS);
        let summary = |conversation: &str| summary(&log, conversation, &me);
        let friends: Vec<Value> = data
            .friends
            .iter()
            .map(|friend| {
                let seen = seen_of(&friend.code);
                let mut view = serde_json::to_value(friend).unwrap_or_default();
                view["name"] = json!(friend.shown_name());
                view["status"] = seen.map_or_else(|| json!({ "state": "offline" }), |seen| serde_json::to_value(&seen.status).unwrap_or_default());
                view["availability"] = json!(seen.map_or(Availability::Online, |seen| seen.availability));
                view["note"] = json!(seen.and_then(|seen| seen.note.clone()));
                view["hosting"] = json!(seen.map(|seen| seen.hosting.clone()).unwrap_or_default());
                view["unread"] = json!(log.unread(&format!("friend:{}", friend.code), &me));
                view
            })
            .collect();
        let groups: Vec<Value> = data.parties.iter().map(|party| {
            let members: Vec<Value> = party
                .members
                .iter()
                .map(|code| {
                    let mine = *code == me;
                    let status = if mine { Status::Online } else { seen_of(code).map_or(Status::Offline, |seen| seen.status.clone()) };
                    let face = if mine { data.profile.face.clone() } else { data.friend(code).and_then(|friend| friend.profile.face.clone()) };
                    json!({ "code": code, "name": if mine { data.profile.name.clone() } else { data.name_of(code) }, "face": face, "status": status, "me": mine, "leader": party.leader == *code })
                })
                .collect();
            let mut view = serde_json::to_value(party).unwrap_or_default();
            view["membersShown"] = json!(members);
            view["leading"] = json!(party.leader == me);
            view["nextLeader"] = json!(party.next_leader(&me).map(|code| data.name_of(code)));
            view["limit"] = json!(social::PARTY_LIMIT);
            view["chat"] = summary(&format!("party:{}", party.id));
            view
        }).collect();
        let conversations: Vec<Value> = log.conversations.keys().map(|conversation| summary(conversation)).collect();
        json!({
            "enabled": true,
            "code": me,
            "friendCode": social::parse_code(&me).map(|key| friend_codes::code_of(&key)).unwrap_or_default(),
            "profile": data.profile,
            "availability": data.availability,
            "statusText": data.status_text,
            "friends": friends,
            "incoming": data.incoming,
            "outgoing": data.outgoing,
            "groups": groups,
            "invites": data.invites,
            "serverInvites": data.server_invites,
            "conversations": conversations,
            "serverChats": server_chats,
            "blocked": data.blocked,
            "readReceipts": data.read_receipts,
            "findableByName": data.findable_by_name,
            "throughComputer": false,
            "own": self.is_own(),
        })
    }

    pub fn looking(&self, conversation: Option<String>) {
        let there = conversation.as_deref().is_some_and(is_server);
        *lock(&self.0.viewing) = conversation;
        if there && self.is_own() {
            let friends = self.clone();
            tokio::spawn(async move { friends.look_over().await });
        }
    }

    /// A conversation's messages, read from now on.
    pub async fn chat(&self, conversation: &str) -> Result<Value, String> {
        if is_server(conversation) {
            if self.is_own() {
                return Ok(self.read_there(conversation));
            }
            let (phone, computer) = self.computer().ok_or("A server's chat comes through your computer. Turn it on and open Wisp there.")?;
            return phone.call(&computer, "get_chat", json!({ "conversation": conversation })).await.map_err(|error| error.to_string());
        }
        let me = self.me().ok_or("Friends is off.")?;
        let (unread, messages) = self.change_chat(|log| {
            let unread: Vec<(String, String)> = log.unread_messages(conversation, &me).map(|message| (message.from.clone(), message.id.clone())).collect();
            log.mark_read(conversation, now_ms());
            (unread, log.messages(conversation).to_vec())
        });
        let computer = self.computer();
        if computer.is_some() || !unread.is_empty() {
            let friends = self.clone();
            let conversation = conversation.to_string();
            tokio::spawn(async move {
                // The computer marks it read there, and tells whoever wrote; without it, this does.
                // It's told even when all was read here already: it may not know that yet.
                if let Some((phone, computer)) = computer {
                    let _ = phone.call(&computer, "companion_read", json!({ "conversation": conversation })).await;
                } else if lock(&friends.0.data).read_receipts {
                    let party_id = conversation.strip_prefix("party:").map(str::to_string);
                    let mut by_sender: HashMap<String, Vec<String>> = HashMap::new();
                    for (from, id) in unread {
                        by_sender.entry(from).or_default().push(id);
                    }
                    for (from, ids) in by_sender {
                        friends.send(&from, &Message::Receipt { ids, party_id: party_id.clone(), read: true }).await;
                    }
                }
            });
        }
        serde_json::to_value(messages).map_err(|error| error.to_string())
    }

    fn recipients(&self, conversation: &str, me: &str) -> Result<(Vec<String>, Option<String>), String> {
        let data = lock(&self.0.data);
        if let Some(code) = conversation.strip_prefix("friend:") {
            return if data.is_friend(code) { Ok((vec![code.to_string()], None)) } else { Err("You aren't friends with them anymore.".into()) };
        }
        let party = conversation.strip_prefix("party:").and_then(|id| data.party(id)).ok_or("You aren't in that group anymore.")?;
        Ok((party.others(me).into_iter().filter(|member| !data.is_blocked(member)).collect(), Some(party.id.clone())))
    }

    /// Says something. It shows at once as sending, and moves on as it gets there.
    pub async fn say(&self, conversation: &str, text: &str, reply_to: Option<String>) -> Result<Value, String> {
        let text = social::clean_chat(text);
        if text.is_empty() {
            return Err("Write something first.".into());
        }
        if is_server(conversation) {
            if self.is_own() {
                return self.say_there(conversation, &text);
            }
            let (phone, computer) = self.computer().ok_or("A server's chat comes through your computer. Turn it on and open Wisp there.")?;
            return phone.call(&computer, "send_chat", json!({ "conversation": conversation, "text": text, "replyTo": reply_to })).await.map_err(|error| error.to_string());
        }
        let me = self.me().ok_or("Friends is off.")?;
        let (to, party_id) = self.recipients(conversation, &me)?;
        let now = now_ms();
        let message = ChatMessage { reply_to, ..ChatMessage::outgoing(wisp_core::journal::new_id(now), &me, &text, now) };
        let messages = self.change_chat(|log| {
            log.add(conversation, message.clone());
            log.mark_read(conversation, now);
            log.messages(conversation).to_vec()
        });
        *lock(&self.0.typed) = None;
        let (friends, conversation) = (self.clone(), conversation.to_string());
        tokio::spawn(async move {
            friends.connect().await;
            friends.deliver(conversation, message, to, party_id).await;
        });
        serde_json::to_value(messages).map_err(|error| error.to_string())
    }

    /// Sends one of our messages, records how it went, and tells the computer.
    async fn deliver(&self, conversation: String, message: ChatMessage, to: Vec<String>, party_id: Option<String>) {
        let wire = Message::Chat { id: Some(message.id.clone()), party_id, text: message.text.clone(), reply_to: message.reply_to.clone(), sent: Some(message.at) };
        let sends: Vec<_> = to
            .iter()
            .map(|code| {
                let (friends, code, wire) = (self.clone(), code.clone(), wire.clone());
                tokio::spawn(async move { friends.send(&code, &wire).await })
            })
            .collect();
        let mut sent = to.is_empty();
        for sending in sends {
            sent |= sending.await.unwrap_or(false);
        }
        let state = if sent { Delivery::Sent } else { Delivery::Failed };
        // Deleted meanwhile: the computer needn't hear of it.
        let there = self.change_chat(|log| log.set_delivery(&conversation, &message.id, state));
        self.chat_changed(&conversation);
        if sent && there && !self.is_own() {
            let said = ChatMessage { delivery: Some(Delivery::Sent), ..message };
            self.owe(|owed| owed.push((conversation, said)));
            self.pull_soon();
        }
    }

    /// Sends what didn't go a little while ago, now that there's a connection again.
    async fn resend(&self) {
        let Some(me) = self.me() else {
            return;
        };
        let now = now_ms();
        let waiting = lock(&self.0.chat).undelivered(&me);
        for (conversation, message) in waiting.into_iter().filter(|(_, message)| (RESEND_AFTER_MS..RESEND_WITHIN_MS).contains(&(now - message.at))) {
            if let Ok((to, party_id)) = self.recipients(&conversation, &me) {
                self.deliver(conversation, message, to, party_id).await;
            }
        }
    }

    /// One of our messages that never left this phone, so no computer knows it.
    fn unsent(&self, conversation: &str, id: &str) -> Option<ChatMessage> {
        let me = self.me()?;
        lock(&self.0.chat).get(conversation, id).filter(|message| unsent(message, &me)).cloned()
    }

    async fn retry(&self, conversation: &str, message: ChatMessage) -> Result<Value, String> {
        let me = self.me().ok_or("Friends is off.")?;
        let (to, party_id) = self.recipients(conversation, &me)?;
        self.change_chat(|log| log.set_delivery(conversation, &message.id, Delivery::Sending));
        let (friends, conversation) = (self.clone(), conversation.to_string());
        tokio::spawn(async move {
            friends.connect().await;
            friends.deliver(conversation, message, to, party_id).await;
        });
        Ok(Value::Null)
    }

    /// Takes one of our messages away, here and on the computer.
    async fn delete(&self, conversation: &str, id: &str) -> Result<Value, String> {
        let mine = || self.me().is_some_and(|me| lock(&self.0.chat).get(conversation, id).is_some_and(|message| message.from == me));
        // Nobody else has the phone's own account, so its messages are only here.
        let only_here = if self.is_own() { mine() } else { self.unsent(conversation, id).is_some() };
        match self.computer() {
            Some((phone, computer)) => {
                let done = phone.call(&computer, "delete_chat_message", json!({ "conversation": conversation, "id": id })).await;
                if let (Err(error), false) = (done, only_here) {
                    return Err(error.to_string());
                }
            }
            None if only_here => {}
            None if self.is_own() => return Err("Only your own messages can be deleted.".into()),
            None => return Err("Your computer has to be on for that, with Wisp open.".into()),
        }
        self.change_chat(|log| log.delete(conversation, id));
        self.owe(|owed| owed.retain(|(_, message)| message.id != id));
        Ok(Value::Null)
    }

    pub async fn typing(&self, conversation: &str) {
        if is_server(conversation) {
            return;
        }
        {
            let mut typed = lock(&self.0.typed);
            if typed.as_ref().is_some_and(|(at, when)| at == conversation && when.elapsed() < TYPING_EVERY) {
                return;
            }
            *typed = Some((conversation.to_string(), Instant::now()));
        }
        let Some((to, party_id)) = self.me().and_then(|me| self.recipients(conversation, &me).ok()) else {
            return;
        };
        for code in to {
            self.send(&code, &Message::Typing { party_id: party_id.clone() }).await;
        }
    }

    /// Something on the Friends page: the computer does it. A few that matter do without it.
    pub async fn act(&self, method: &str, params: Value) -> Result<Value, String> {
        let (conversation, id) = (params["conversation"].as_str().unwrap_or_default(), params["id"].as_str().unwrap_or_default());
        if !is_server(conversation) {
            match method {
                "delete_chat_message" => return self.delete(conversation, id).await,
                "retry_chat" => {
                    if let Some(message) = self.unsent(conversation, id) {
                        return self.retry(conversation, message).await;
                    }
                }
                _ => {}
            }
        }
        if self.is_own() {
            return self.do_own(method, &params).await;
        }
        if let Some((phone, computer)) = self.computer() {
            let done = phone.call(&computer, method, params).await.map_err(|error| error.to_string());
            self.pull_soon();
            return done;
        }
        let me = self.me().ok_or("Friends is off.")?;
        let code = params["code"].as_str().unwrap_or_default().to_string();
        match method {
            "accept_friend" => {
                self.change(|data| data.accept(&code, now_ms())).ok_or("That request is gone.")?;
                let message = Message::Accept { profile: lock(&self.0.data).profile.clone() };
                self.send(&code, &message).await;
            }
            "join_party" => {
                let party = self.change(|data| data.join(params["partyId"].as_str().unwrap_or_default(), &me)).ok_or("That invite is gone.")?;
                let (name, able) = {
                    let data = lock(&self.0.data);
                    (data.profile.name.clone(), data.several)
                };
                let join = Message::PartyJoin { party_id: party.id.clone(), name: Some(name), able };
                for member in party.others(&me) {
                    self.send(&member, &join).await;
                }
            }
            _ => return Err("Your computer has to be on for that, with Wisp open.".into()),
        }
        self.changed();
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_message_that_never_left_is_handled_here() {
        let dir = std::env::temp_dir().join(format!("wisp-phone-unsent-{}", now_ms()));
        let friends = Friends::new(&dir, None, Arc::new(|_| {}));
        let me = friends.change(|data| {
            data.enabled = true;
            social::code_of(&data.keys().public_key())
        });
        let mine = |id: &str, delivery| ChatMessage { delivery: Some(delivery), ..ChatMessage::outgoing(id, &me, "hi", now_ms()) };
        friends.change_chat(|log| {
            log.add("friend:fox", mine("failed", Delivery::Failed));
            log.add("friend:fox", mine("stuck", Delivery::Sending));
            log.add("friend:fox", mine("gone", Delivery::Sent));
            log.add("friend:fox", ChatMessage::new("theirs", "fox", "hi", now_ms()));
        });
        let at = |id: &str| json!({ "conversation": "friend:fox", "id": id });
        // With no computer to ask: the ones only this phone has go, and nothing else does.
        assert!(friends.act("delete_chat_message", at("failed")).await.is_ok());
        assert!(friends.act("delete_chat_message", at("stuck")).await.is_ok());
        assert!(friends.act("delete_chat_message", at("gone")).await.is_err());
        assert!(friends.act("delete_chat_message", at("theirs")).await.is_err());
        let left: Vec<String> = lock(&friends.0.chat).messages("friend:fox").iter().map(|message| message.id.clone()).collect();
        assert_eq!(left, ["gone", "theirs"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_was_read_with_the_computer_off_is_told_later() {
        let mut log = ChatLog::default();
        log.add("friend:fox", ChatMessage::new("one", "fox", "hi", 100));
        log.add("friend:fox", ChatMessage::new("mine", "me", "hello", 150));
        assert!(!read_only_here(&log, "friend:fox", "me", 0), "not read here either");
        log.mark_read("friend:fox", 200);
        assert!(read_only_here(&log, "friend:fox", "me", 50));
        // It knows: only my own is newer than what it read.
        assert!(!read_only_here(&log, "friend:fox", "me", 120));
        log.add("friend:fox", ChatMessage::new("two", "fox", "still there?", 300));
        assert!(!read_only_here(&log, "friend:fox", "me", 50), "one came since");
    }

    #[test]
    fn a_computer_that_is_behind_is_caught_up() {
        let now = 10_000_000;
        let said = |id: &str, at: i64| ChatMessage::new(id.to_string(), "fox", "hi", at);
        let mut log = ChatLog::default();
        log.add("friend:fox", said("a", now - 500_000));
        log.add("party:p", said("b", now - 1_000));
        log.mark_read("friend:fox", now);
        let theirs = |unread: u64, last: Value| json!({ "conversation": "friend:fox", "unread": unread, "last": last });
        let party = json!({ "conversation": "party:p", "unread": 0, "last": null });

        // Read here, not there yet; and a group message only this phone has so far.
        let mut view = json!({ "conversations": [theirs(1, json!({ "id": "a", "at": now - 500_000 }))], "partyChat": party, "groups": [{ "id": "p", "chat": party }] });
        assert_eq!(catch_up(&mut view, &log, "me", now), vec!["friend:fox".to_string()]);
        assert_eq!(view["conversations"][0]["unread"], 0);
        assert_eq!((view["partyChat"]["unread"].as_u64(), view["partyChat"]["last"]["id"].as_str()), (Some(1), Some("b")));
        assert_eq!(view["groups"][0]["chat"], view["partyChat"]);

        // Something newer there stays unread, and an old one that's gone there isn't brought back.
        let mut view = json!({ "conversations": [theirs(2, json!({ "id": "c", "at": now })), theirs(0, Value::Null)], "partyChat": null });
        assert!(catch_up(&mut view, &log, "me", now).is_empty());
        assert_eq!((view["conversations"][0]["unread"].as_u64(), &view["conversations"][1]["last"]), (Some(2), &Value::Null));
    }
}
