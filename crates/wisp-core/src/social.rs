//! Friends and groups without a server.
//!
//! Each Wisp makes its own key; its public half, as an `npub…` code, is the friend code people
//! swap. Friend requests, "what I'm playing" and party invites travel through public Nostr
//! relays inside NIP-59 gift wraps: end-to-end encrypted (NIP-44) and sent from a throwaway
//! key, so a relay sees neither what's said nor who sent it, only who it's for. Nobody at Wisp
//! runs anything, and the feature is off until the player turns it on.
//!
//! This module holds the state and the rules (pure, so they're tested without a network) and
//! the wire format; the app drives the relay connection.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nostr::nips::nip59::{GiftWrapBuilder, UnwrappedGift};
use nostr::prelude::*;
use serde::{Deserialize, Serialize};

pub use nostr_sdk::prelude::ClientNotification;
pub use nostr_sdk::prelude::StreamExt;
pub use nostr_sdk::prelude::{Event, PublicKey};

/// Everything the relays send, as a stream.
pub type Notifications = std::pin::Pin<Box<dyn futures_core::Stream<Item = ClientNotification> + Send>>;

/// Relays used until the player picks their own. Any Nostr relay that accepts gift wraps and hands
/// them back to whoever they're for works; each of these did both in `relay_check` (2026-12-13).
pub const DEFAULT_RELAYS: [&str; 5] = ["wss://nos.lol", "wss://relay.primal.net", "wss://nostr.mom", "wss://offchain.pub", "wss://relay.snort.social"];
/// Relays Wisp used to use and stopped: relay.damus.io takes gift wraps but never hands them back,
/// and often holds a send up for ten seconds or more.
const RETIRED_RELAYS: [&str; 1] = ["wss://relay.damus.io"];
/// How long one relay gets to say it took a message.
const SEND_WITHIN: Duration = Duration::from_secs(6);
/// How long connecting waits for the relays before going on (they keep connecting after).
const CONNECT_WITHIN: Duration = Duration::from_secs(5);
/// How long the first relay that's there waits for the others.
const OTHERS_WITHIN: Duration = Duration::from_millis(800);
/// The kind of the (never published) inner event: Wisp's own.
pub const RUMOR_KIND: u16 = 4510;
/// A friend who hasn't said they're around for this long is shown offline.
pub const PRESENCE_TTL_MS: i64 = 6 * 60 * 1000;
/// How often presence is re-sent while Wisp is open.
pub const PRESENCE_EVERY: Duration = Duration::from_secs(4 * 60);
const NAME_LIMIT: usize = 32;
const NOTE_LIMIT: usize = 200;
/// The longest custom status ("Building the castle").
pub const STATUS_TEXT_LIMIT: usize = 80;
const NICKNAME_LIMIT: usize = 32;
const BLOCKED_LIMIT: usize = 500;
/// People in one group: every message goes to each of them on its own.
pub const PARTY_LIMIT: usize = 20;
/// Groups at once (a stranger can't add to them: only a friend's invite we took does).
const PARTIES_LIMIT: usize = 50;
/// Invites and joins still waiting for their other half.
const PASSES_LIMIT: usize = 100;
const SEEN_LIMIT: usize = 2000;
/// The longest chat message.
pub const CHAT_TEXT_LIMIT: usize = 1000;
/// Messages kept per conversation.
const CHAT_KEPT: usize = 1000;
/// Message ids a receipt can name at once.
const RECEIPT_IDS: usize = 50;
/// Lines of a server's chat a message can carry, and the longest reason a host gives.
const SERVER_CHAT_LINES: usize = 100;
const REASON_LIMIT: usize = 200;
/// Ids of server chat messages remembered: enough for the copies other relays hand over.
const PASSING_LIMIT: usize = 500;
/// Asking to join and answering only count while fresh: an old one sitting on a relay is ignored.
pub const JOIN_FRESH_MS: i64 = 2 * 60 * 1000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub name: String,
    /// The face of the skin they wear, as a tiny PNG data URL.
    pub face: Option<String>,
}

impl Profile {
    /// Trims what a stranger sent before it's stored or shown.
    fn cleaned(mut self) -> Self {
        self.name = self.name.trim().chars().filter(|c| !c.is_control()).take(NAME_LIMIT).collect();
        if self.name.is_empty() {
            self.name = "Wisp player".into();
        }
        self.face = self.face.filter(|face| face.starts_with("data:image/png;base64,") && face.len() < 4096);
        self
    }
}

/// What a friend is up to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Status {
    Online,
    Playing {
        /// The instance, e.g. "Fabric 26.3", if they share it.
        label: Option<String>,
        /// The world, if they share it.
        world: Option<String>,
        since: i64,
    },
    Offline,
}

/// How someone wants to come across, whatever they're doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Availability {
    #[default]
    Online,
    /// Around, but not at the keyboard.
    Away,
    /// Do not disturb: friends see it, and Wisp keeps its own alerts quiet.
    Busy,
    /// Shown as offline to friends, while still seeing them and getting messages.
    Invisible,
}

/// A server someone hosts, as friends see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCard {
    pub id: String,
    pub name: String,
    pub game_version: String,
    /// "vanilla", "fabric", "quilt", "forge" or "neoforge".
    pub loader: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    /// Up and taking players right now.
    #[serde(default)]
    pub online: bool,
    /// Starting up: friends who ask to join are let in once it's up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starting: bool,
    #[serde(default)]
    pub players: u32,
    #[serde(default)]
    pub max_players: u32,
    /// How many mods its instance has (friends who join get them).
    #[serde(default)]
    pub mods: u32,
    /// A plugin server's software ("paper", "purpur", "folia", "spigot"); players join with
    /// plain Minecraft.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software: Option<String>,
    /// The key the host's skin server signs with (base64 DER), so a game joining it from its own
    /// server list trusts everyone's skins from the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_key: Option<String>,
    /// Where phones and tablets come in ("host:port"), while they can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phones: Option<String>,
}

impl ServerCard {
    fn cleaned(mut self) -> Self {
        self.name = self.name.trim().chars().filter(|c| !c.is_control()).take(48).collect();
        if self.name.is_empty() {
            self.name = "Server".into();
        }
        self.id = self.id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(64).collect();
        self.game_version = self.game_version.chars().filter(|c| !c.is_control()).take(32).collect();
        self.loader = self.loader.chars().filter(char::is_ascii_lowercase).take(16).collect();
        self.software = self.software.map(|software| software.chars().filter(char::is_ascii_lowercase).take(16).collect::<String>()).filter(|software| !software.is_empty());
        self.loader_version = self.loader_version.map(|version| version.chars().filter(|c| !c.is_control()).take(48).collect());
        self.skin_key = self.skin_key.filter(|key| key.len() < 4096 && key.chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c)));
        // It ends up in a link that opens the game: a name or an address, and a port.
        self.phones = self.phones.filter(|address| opens_in_game(address));
        self
    }
}

/// Whether an address someone sent is just a name or an address, and a port.
pub fn opens_in_game(address: &str) -> bool {
    address.len() < 120 && address.rsplit_once(':').is_some_and(|(host, port)| !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')) && port.parse::<u16>().is_ok_and(|port| port > 0))
}

/// Who's asking to join, as Minecraft knows them (so the host can let them in by name).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    pub name: String,
    /// 32 hex digits.
    pub uuid: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Party {
    pub id: String,
    pub name: String,
    /// The friend code of whoever made it; they keep the member list.
    pub leader: String,
    pub members: Vec<String>,
    pub created: i64,
    /// Everyone in it can bring friends, not only its leader. Older Wisps leave it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
    /// One of Wisp's own pictures, by name. None: the faces of who's in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// Members whose Wisp knows how to lead one it didn't start: one of them takes over when the
    /// leader goes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub able: Vec<String>,
    /// What everyone's called, for members who aren't friends with each other.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
}

impl Party {
    pub fn has(&self, code: &str) -> bool {
        self.members.iter().any(|member| member == code)
    }

    /// Everyone in it but us.
    pub fn others(&self, me: &str) -> Vec<String> {
        self.members.iter().filter(|member| *member != me).cloned().collect()
    }

    /// Who leads it once `code` has gone: the member who's been in it longest and whose Wisp can.
    /// Everyone works it out alike, from the same list.
    pub fn next_leader(&self, code: &str) -> Option<&String> {
        self.members.iter().find(|member| *member != code && self.able.contains(member))
    }

    fn drop_member(&mut self, code: &str) {
        self.members.retain(|member| member != code);
        self.able.retain(|member| member != code);
        self.names.remove(code);
    }

    fn add_member(&mut self, code: &str, name: Option<&str>, able: bool) {
        if !self.has(code) {
            self.members.push(code.to_string());
        }
        if able && !self.able.iter().any(|member| member == code) {
            self.able.push(code.to_string());
        }
        if let Some(name) = name.map(clean_name).filter(|name| !name.is_empty()) {
            self.names.insert(code.to_string(), name);
        }
    }

    /// As it's kept, whoever sent it.
    fn cleaned(mut self) -> Self {
        self.id = clean_id(&self.id);
        self.name = party_name(&self.name);
        self.picture = self.picture.map(|picture| clean_id(&picture)).filter(|picture| !picture.is_empty());
        let mut members: Vec<String> = Vec::new();
        for member in self.members {
            if !members.contains(&member) && members.len() < 2 * PARTY_LIMIT {
                members.push(member);
            }
        }
        self.able.retain(|member| members.contains(member));
        self.able.truncate(2 * PARTY_LIMIT);
        self.names = self.names.into_iter().filter(|(code, _)| members.contains(code)).map(|(code, name)| (code, clean_name(&name))).filter(|(_, name)| !name.is_empty()).collect();
        self.members = members;
        self
    }
}

fn clean_name(name: &str) -> String {
    name.trim().chars().filter(|c| !c.is_control() && !is_trick(*c)).take(NAME_LIMIT).collect()
}

fn party_name(name: &str) -> String {
    let name = clean_name(name);
    if name.is_empty() { "Group".into() } else { name }
}

/// Someone asked to a group, or who joined it: the other half is still on its way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pass {
    pub party_id: String,
    pub code: String,
    #[serde(default)]
    pub name: Option<String>,
}

/// What leaving a group takes: who hears of it, and what.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaving {
    pub party: Party,
    pub to: Vec<String>,
    pub message: Message,
}

/// What travels inside a gift wrap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Message {
    Request { profile: Profile, note: Option<String> },
    Accept { profile: Profile },
    Remove,
    Presence {
        profile: Profile,
        status: Status,
        /// Servers they host that friends can join right now.
        #[serde(default)]
        hosting: Vec<ServerCard>,
        /// Just come online: friends answer with their own presence at once, instead of at their
        /// next heartbeat (minutes away).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hello: bool,
        /// Away or busy (older Wisps leave it out: online).
        #[serde(default, skip_serializing_if = "is_online")]
        availability: Availability,
        /// Their own words: "Building the castle".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        /// When it was sent, to the millisecond: a wrap only tells the second, and two in one
        /// second (gone and back again) can arrive in any order.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sent: Option<i64>,
        /// Their Wisp can be in several groups, and join one through anybody in it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        groups: bool,
    },
    PartyInvite { party: Party },
    /// To everyone in it: they've been asked by `from` (only when anyone can bring friends).
    PartyAsked { party_id: String, code: String },
    /// To everyone in it (older Wisps only told the leader, and only the leader's listened).
    PartyJoin {
        party_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// Their Wisp knows several groups (see `Party::able`).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        able: bool,
    },
    /// From the leader: how the group is now. Without us in it, we're out; with nobody, it's over.
    /// With another leader, they lead it from now on.
    PartyUpdate { party: Party },
    PartyLeave { party_id: String },
    /// An invite to a server the sender hosts.
    ServerInvite { server: ServerCard },
    /// Asks to join a server the receiver hosts, with how to reach the asker (see `tunnel`).
    JoinRequest {
        server_id: String,
        /// Ties the answer to this ask.
        session: String,
        offer: crate::tunnel::Offer,
        #[serde(default)]
        player: Option<Player>,
    },
    /// The host's answer: how to reach it, or why not.
    JoinAnswer {
        session: String,
        #[serde(default)]
        offer: Option<crate::tunnel::Offer>,
        #[serde(default)]
        server: Option<ServerCard>,
        #[serde(default)]
        error: Option<String>,
        /// The server is still starting: ask again in a moment (the error says so for older Wisps).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        starting: bool,
    },
    /// What went wrong when the sender tried to join a server the receiver hosts: their Wisp's
    /// steps and what it made of them, sent when they chose to.
    JoinReport {
        #[serde(default)]
        server_id: Option<String>,
        report: crate::netlog::JoinReport,
    },
    /// A chat message to a friend, or to everyone in a party (sent to each of them).
    Chat {
        /// The sender's id for it, so receipts can name it (older Wisps leave it out).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default)]
        party_id: Option<String>,
        text: String,
        /// The message it answers.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reply_to: Option<String>,
        /// When the sender sent it, in Unix milliseconds: the wrap only says the second, and
        /// messages sent a moment apart must still read in order.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sent: Option<i64>,
    },
    /// Messages arrived (and, with `read`, were seen), so the sender's ticks move on.
    Receipt {
        ids: Vec<String>,
        #[serde(default)]
        party_id: Option<String>,
        #[serde(default)]
        read: bool,
    },
    /// Writing a message right now (lasts a few seconds).
    Typing {
        #[serde(default)]
        party_id: Option<String>,
    },
    /// An instance the sender shares with the receiver, or a newer version of it (see `setups`):
    /// one of `parts` messages, each with its share of the files.
    Setup { setup: crate::setups::Setup, part: u32, parts: u32 },
    /// What the receiver of a setup has of it, and whether they follow it (None: not said yet).
    SetupHave {
        id: String,
        rev: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        following: Option<bool>,
    },
    /// The sender doesn't share this instance any more.
    SetupEnded { id: String },
    /// The sender gave the receiver a role on a server they host, or changed it (`role` None:
    /// took it away). The receiver can then moderate it from their own Wisp.
    ServerRole {
        server_id: String,
        server_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
        #[serde(default)]
        powers: Vec<crate::hosting::roles::Power>,
    },
    /// A member asks the host's Wisp to do something on a server; their role decides.
    Moderate { server_id: String, session: String, action: ModAction },
    /// The host's answer: the server as the member may see it now, or why not.
    ModerateAnswer {
        session: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        view: Option<ModView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// Asks for the chat of a server the receiver hosts, from the line after `after` on (see
    /// `server_chat`). Sent again every few minutes for as long as it's wanted.
    ServerChatWatch {
        server_id: String,
        /// The last line the asker has.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<String>,
        /// It's on their screen: lines are wanted right away.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        open: bool,
    },
    /// The host's answer, and every batch of lines after it.
    ServerChatLines {
        server_id: String,
        #[serde(default)]
        lines: Vec<crate::server_chat::ChatLine>,
        /// The player the host knows the receiver as.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<String>,
        /// Why they can't read the chat.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refused: Option<String>,
        /// Why they can't speak right now.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quiet: Option<String>,
        /// What to say once in the server's chat to show which player they are, for those who
        /// play on a phone (see `server_chat::rules::Proofs`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proof: Option<String>,
    },
    /// Asks the host's Wisp to say something in a server's chat.
    ServerChatSay {
        server_id: String,
        /// The sender's id for it: the same one when it's sent again.
        id: String,
        text: String,
    },
    /// The host's answer: the line as everyone there saw it, or why it wasn't said.
    ServerChatSaid {
        server_id: String,
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<crate::server_chat::ChatLine>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
}

impl Message {
    /// Server chat: many small messages that are over in minutes.
    pub fn is_server_chat(&self) -> bool {
        matches!(self, Self::ServerChatWatch { .. } | Self::ServerChatLines { .. } | Self::ServerChatSay { .. } | Self::ServerChatSaid { .. })
    }
}

/// What a member asks the host's Wisp to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ModAction {
    /// Nothing: how the server is.
    Look,
    Kick { name: String },
    Ban { name: String },
    Pardon { name: String },
    Whitelist { name: String, add: bool },
    /// Any console command.
    Command { command: String },
    Start,
    Stop,
    Restart,
}

/// A server as one of its members sees it from their own Wisp.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModView {
    pub name: String,
    /// "stopped", "preparing", "starting", "running", "stopping" or "crashed".
    pub state: String,
    #[serde(default)]
    pub players: Vec<String>,
    #[serde(default)]
    pub max_players: u32,
    /// Their role's name, and what it lets them do.
    pub role: String,
    #[serde(default)]
    pub powers: Vec<crate::hosting::roles::Power>,
    /// For roles that manage them.
    #[serde(default)]
    pub whitelist: Vec<String>,
    #[serde(default)]
    pub banned: Vec<String>,
    /// The console's last lines, for roles that may use it.
    #[serde(default)]
    pub console: Vec<String>,
    /// Phones can join it, so somebody can be added by their gamertag.
    #[serde(default)]
    pub phones: bool,
}

impl ModView {
    /// Fit to show: what came over the wire is the host's word, but kept short and printable.
    pub fn cleaned(self) -> Self {
        let line = |text: &str, limit: usize| text.chars().filter(|c| !c.is_control()).take(limit).collect::<String>();
        let names = |names: Vec<String>| names.into_iter().take(500).map(|name| line(&name, 16)).collect();
        Self {
            name: line(&self.name, NAME_LIMIT),
            state: line(&self.state, 16),
            players: names(self.players),
            max_players: self.max_players,
            role: line(&self.role, NAME_LIMIT),
            powers: self.powers,
            whitelist: names(self.whitelist),
            banned: names(self.banned),
            console: self.console.into_iter().rev().take(200).rev().map(|text| line(&text, 1000)).collect(),
            phones: self.phones,
        }
    }
}

/// A server a friend gave us a role on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Moderating {
    /// The host's friend code.
    pub host: String,
    pub server_id: String,
    pub server_name: String,
    pub role: String,
    #[serde(default)]
    pub powers: Vec<crate::hosting::roles::Power>,
    pub since: i64,
}

fn is_online(availability: &Availability) -> bool {
    *availability == Availability::Online
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub code: String,
    pub profile: Profile,
    pub since: i64,
    #[serde(default)]
    pub last_seen: Option<i64>,
    /// What this player calls them, instead of their own name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    /// Pinned to the top of the list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    /// Their messages arrive without an alert.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    /// Their Wisp can be in several groups (it says so with every presence).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub groups: bool,
}

impl Friend {
    pub fn new(code: &str, profile: Profile, since: i64, last_seen: Option<i64>) -> Self {
        Self { code: code.to_string(), profile, since, last_seen, nickname: None, favorite: false, muted: false, groups: false }
    }

    /// The name shown for them: the nickname given, else their own.
    pub fn shown_name(&self) -> &str {
        self.nickname.as_deref().unwrap_or(&self.profile.name)
    }
}

/// Someone this player never wants to hear from: their requests, messages and invites are dropped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocked {
    pub code: String,
    pub name: String,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendRequest {
    pub code: String,
    pub profile: Profile,
    #[serde(default)]
    pub note: Option<String>,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartyInvite {
    pub party: Party,
    pub from: String,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInvite {
    pub server: ServerCard,
    pub from: String,
    pub at: i64,
}

/// Everything kept on disk.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SocialData {
    pub enabled: bool,
    /// The secret key, hex. Never leaves this computer.
    pub secret: Option<String>,
    pub profile: Profile,
    /// Show friends the instance and world being played.
    pub share_activity: bool,
    pub friends: Vec<Friend>,
    pub incoming: Vec<FriendRequest>,
    pub outgoing: Vec<FriendRequest>,
    /// The groups we're in, oldest first.
    #[serde(deserialize_with = "readable")]
    pub parties: Vec<Party>,
    /// The one group there could be before (see `settled`). Only older phones are still told of it.
    #[serde(deserialize_with = "readable", serialize_with = "the_one", skip_serializing_if = "Vec::is_empty")]
    pub party: Vec<Party>,
    /// The Wisp that keeps this can be in several groups.
    pub several: bool,
    /// People asked to a group of ours who haven't said yes, and people who have before we heard
    /// they were asked.
    pub asked: Vec<Pass>,
    pub knocking: Vec<Pass>,
    pub invites: Vec<PartyInvite>,
    /// Invites to friends' servers.
    pub server_invites: Vec<ServerInvite>,
    pub relays: Vec<String>,
    /// Inner event ids already handled: the same wrap can arrive from several relays.
    pub seen: Vec<String>,
    pub blocked: Vec<Blocked>,
    pub availability: Availability,
    /// Their own words friends see beside their status.
    pub status_text: Option<String>,
    /// Friends see when their messages have been read.
    #[serde(default = "yes")]
    pub read_receipts: bool,
    /// Others can find them by their Minecraft name (see `friend_names`).
    #[serde(default = "yes")]
    pub findable_by_name: bool,
    /// The Minecraft name their card is filed under now, to take back when it changes.
    pub listed_name: Option<String>,
    /// Friends' servers we have a role on.
    pub moderating: Vec<Moderating>,
    /// Like `seen`, for server chat. Kept apart because there's so much of it: it would push out
    /// the ids of requests and removals, which relays still hold and would then count twice.
    #[serde(skip)]
    passing: std::collections::VecDeque<String>,
}

fn yes() -> bool {
    true
}

/// Groups, or the one there was. Anything unreadable is left out rather than losing the whole
/// file, which holds the secret key.
fn readable<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Party>, D::Error> {
    Ok(match serde_json::Value::deserialize(from)? {
        serde_json::Value::Array(all) => all.into_iter().filter_map(|one| serde_json::from_value(one).ok()).collect(),
        one => serde_json::from_value(one).ok().into_iter().collect(),
    })
}

fn the_one<S: serde::Serializer>(parties: &[Party], to: S) -> Result<S::Ok, S::Error> {
    parties.first().serialize(to)
}

#[derive(Debug, thiserror::Error)]
pub enum SocialError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("that isn't a friend code (they start with npub1)")]
    BadCode,
    #[error("that's your own code")]
    OwnCode,
    #[error("you're already friends")]
    AlreadyFriends,
    #[error("you blocked them; unblock them first")]
    Blocked,
    #[error("none of the relays took it: {0}")]
    NotDelivered(String),
    #[error("only the group's leader can do that")]
    NotLeader,
    #[error("the group is full")]
    PartyFull,
    #[error("{0}")]
    Other(String),
}

/// What an incoming message changed, for the app to react to (reply, refresh, tell the player).
#[derive(Debug, Clone, PartialEq)]
pub enum Applied {
    Nothing,
    NewRequest { from: String, name: String },
    /// A request from someone we'd asked too, or a repeat from a friend: we're friends; reply Accept.
    BecameFriends { code: String, name: String, reply: bool },
    Accepted { code: String, name: String },
    Removed { code: String },
    Presence { code: String, status: Status, hello: bool, availability: Availability, note: Option<String> },
    Invited { from: String, party_id: String, party: String },
    /// A group we lead changed: tell everyone in it.
    PartyChanged { id: String },
    PartyUpdated,
    /// A group is over, or (`out`) goes on without us.
    PartyEnded { id: String, name: String, out: bool },
    ServerInvited { from: String, server: String },
    /// A friend wants to join a server we host (the app checks it and answers).
    JoinRequested { from: String, server_id: String, session: String, offer: crate::tunnel::Offer, player: Option<Player> },
    /// A host answered our ask to join.
    JoinAnswered { from: String, session: String, offer: Option<crate::tunnel::Offer>, server: Option<ServerCard>, error: Option<String>, starting: bool },
    /// A friend's report of a join to a server we host that didn't work.
    JoinReported { from: String, server_id: Option<String>, report: crate::netlog::JoinReport },
    /// Part of an instance a friend shares.
    SetupArrived { from: String, setup: crate::setups::Setup, part: u32, parts: u32 },
    SetupAnswered { from: String, id: String, rev: i64, following: Option<bool> },
    SetupEnded { from: String, id: String },
    /// A friend gave us a role on their server (or changed it).
    RoleGiven { from: String, server: String, role: String },
    /// A friend took our role on their server away.
    RoleTaken { from: String, server: String },
    /// A member asks us to do something on a server we host (the app checks their role).
    ModerateRequested { from: String, server_id: String, session: String, action: ModAction },
    /// A host answered what we asked of their server.
    ModerateAnswered { from: String, session: String, view: Option<ModView>, error: Option<String> },
    /// A friend wants the chat of a server we host (the app checks whether they may read it).
    ServerChatWatched { from: String, server_id: String, after: Option<String>, open: bool },
    /// Chat from a server `from` hosts, already cleaned, or why we can't read it.
    ServerChatArrived { from: String, server_id: String, lines: Vec<crate::server_chat::ChatLine>, player: Option<String>, refused: Option<String>, quiet: Option<String>, proof: Option<String> },
    /// A friend wants to say something on a server we host (the app checks whether they may).
    ServerChatSaying { from: String, server_id: String, id: String, text: String },
    /// A host answered what we wanted to say on their server.
    ServerChatAnswered { from: String, server_id: String, id: String, line: Option<crate::server_chat::ChatLine>, error: Option<String> },
    /// A chat message, already cleaned, for `conversation` ("party:<id>" or "friend:<code>"),
    /// with the sender's id for it when they gave one.
    Chat { from: String, conversation: String, text: String, id: Option<String>, reply_to: Option<String>, sent: Option<i64> },
    /// Our messages arrived (or were read) at `from`'s end.
    Receipt { from: String, conversation: String, ids: Vec<String>, read: bool },
    /// `from` is writing in `conversation`.
    Typing { from: String, conversation: String },
}

/// A profile as it's kept and shown, whoever sent it: name trimmed, face checked.
pub fn clean_profile(profile: Profile) -> Profile {
    profile.cleaned()
}

/// The friend code (npub) for a public key.
pub fn code_of(public_key: &PublicKey) -> String {
    public_key.to_bech32().unwrap_or_else(|_| public_key.to_hex())
}

/// Reads a friend code people paste: an npub, or a hex key, with stray spaces or `nostr:` in front.
pub fn parse_code(text: &str) -> Result<PublicKey, SocialError> {
    let cleaned = text.trim().trim_start_matches("nostr:");
    PublicKey::parse(cleaned).map_err(|_| SocialError::BadCode)
}

/// The relays to use from what was saved: the retired ones dropped and Wisp's own list always in.
pub fn settled_relays(saved: &[String]) -> Vec<String> {
    let mut relays: Vec<String> = DEFAULT_RELAYS.iter().map(|relay| relay.to_string()).collect();
    for relay in saved {
        let relay = relay.trim().trim_end_matches('/').to_string();
        if relay.starts_with("wss://") && !RETIRED_RELAYS.contains(&relay.as_str()) && !relays.contains(&relay) {
            relays.push(relay);
        }
    }
    relays
}

pub struct SocialStore {
    path: PathBuf,
}

impl SocialStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { path: dir.into().join("social.json") }
    }

    pub fn load(&self) -> SocialData {
        let mut data: SocialData = std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .map_or_else(|| SocialData { share_activity: true, read_receipts: true, findable_by_name: true, ..Default::default() }, SocialData::settled);
        data.relays = settled_relays(&data.relays);
        data
    }

    /// Saves atomically, readable only by this user (it holds the secret key).
    pub fn save(&self, data: &SocialData) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(data).map_err(std::io::Error::other)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(temp, &self.path)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl SocialData {
    /// This Wisp's keys, made the first time they're needed.
    pub fn keys(&mut self) -> Keys {
        if let Some(keys) = self.secret.as_deref().and_then(|secret| Keys::parse(secret).ok()) {
            return keys;
        }
        let keys = Keys::generate();
        self.secret = Some(keys.secret_key().to_secret_hex());
        keys
    }

    pub fn is_friend(&self, code: &str) -> bool {
        self.friends.iter().any(|friend| friend.code == code)
    }

    pub fn is_blocked(&self, code: &str) -> bool {
        self.blocked.iter().any(|blocked| blocked.code == code)
    }

    /// Where we (`me`) stand with a player already: "me", "friend", "blocked", "asked" (we asked
    /// them), "asking" (they asked us), or nothing.
    pub fn already(&self, me: &str, code: &str) -> Option<&'static str> {
        let among = |requests: &[FriendRequest]| requests.iter().any(|request| request.code == code);
        if code == me {
            Some("me")
        } else if self.is_friend(code) {
            Some("friend")
        } else if self.is_blocked(code) {
            Some("blocked")
        } else if among(&self.outgoing) {
            Some("asked")
        } else if among(&self.incoming) {
            Some("asking")
        } else {
            None
        }
    }

    pub fn friend(&self, code: &str) -> Option<&Friend> {
        self.friends.iter().find(|friend| friend.code == code)
    }

    /// The name shown for someone: a friend's nickname or name, a requester's name, else their code.
    pub fn name_of(&self, code: &str) -> String {
        if let Some(friend) = self.friend(code) {
            return friend.shown_name().to_string();
        }
        if let Some(request) = self.incoming.iter().chain(&self.outgoing).find(|request| request.code == code) {
            return request.profile.name.clone();
        }
        self.parties.iter().chain(self.invites.iter().map(|invite| &invite.party)).find_map(|party| party.names.get(code)).cloned().unwrap_or_else(|| short_code(code))
    }

    /// Blocks someone: they stop being a friend, their requests and invites go, and nothing they
    /// send counts from now on. Returns whether they were a friend (the app tells them).
    pub fn block(&mut self, code: &str, now: i64) -> bool {
        let name = self.name_of(code);
        let was_friend = self.is_friend(code);
        self.remove(code);
        self.blocked.retain(|blocked| blocked.code != code);
        self.blocked.push(Blocked { code: code.to_string(), name, at: now });
        if self.blocked.len() > BLOCKED_LIMIT {
            self.blocked.remove(0);
        }
        was_friend
    }

    pub fn unblock(&mut self, code: &str) {
        self.blocked.retain(|blocked| blocked.code != code);
    }

    /// Gives a friend a name of our own (empty takes it away).
    pub fn set_nickname(&mut self, code: &str, nickname: &str) -> bool {
        let Some(friend) = self.friends.iter_mut().find(|friend| friend.code == code) else {
            return false;
        };
        let nickname: String = nickname.trim().chars().filter(|c| !c.is_control()).take(NICKNAME_LIMIT).collect();
        friend.nickname = (!nickname.is_empty()).then_some(nickname);
        true
    }

    pub fn set_favorite(&mut self, code: &str, favorite: bool) -> bool {
        self.friends.iter_mut().find(|friend| friend.code == code).map(|friend| friend.favorite = favorite).is_some()
    }

    pub fn set_muted(&mut self, code: &str, muted: bool) -> bool {
        self.friends.iter_mut().find(|friend| friend.code == code).map(|friend| friend.muted = muted).is_some()
    }

    /// Sets the custom status friends see (empty takes it away).
    pub fn set_status_text(&mut self, text: &str) {
        let text: String = text.trim().chars().filter(|c| !c.is_control()).take(STATUS_TEXT_LIMIT).collect();
        self.status_text = (!text.is_empty()).then_some(text);
    }

    /// Records an outgoing request (the app sends it).
    pub fn request(&mut self, code: &str, my_code: &str, now: i64) -> Result<(), SocialError> {
        if code == my_code {
            return Err(SocialError::OwnCode);
        }
        if self.is_friend(code) {
            return Err(SocialError::AlreadyFriends);
        }
        if self.is_blocked(code) {
            return Err(SocialError::Blocked);
        }
        self.outgoing.retain(|request| request.code != code);
        self.outgoing.push(FriendRequest { code: code.to_string(), profile: Profile { name: short_code(code), face: None }, note: None, at: now });
        Ok(())
    }

    /// Accepts an incoming request (the app sends Accept).
    pub fn accept(&mut self, code: &str, now: i64) -> Option<Friend> {
        let index = self.incoming.iter().position(|request| request.code == code)?;
        let request = self.incoming.remove(index);
        let friend = Friend::new(&request.code, request.profile, now, None);
        self.friends.push(friend.clone());
        Some(friend)
    }

    pub fn decline(&mut self, code: &str) {
        self.incoming.retain(|request| request.code != code);
    }

    pub fn remove(&mut self, code: &str) {
        self.friends.retain(|friend| friend.code != code);
        self.outgoing.retain(|request| request.code != code);
        self.incoming.retain(|request| request.code != code);
        self.invites.retain(|invite| invite.from != code);
        self.server_invites.retain(|invite| invite.from != code);
        self.moderating.retain(|server| server.host != code);
    }

    pub fn party(&self, id: &str) -> Option<&Party> {
        self.parties.iter().find(|party| party.id == id)
    }

    /// The group meant by `id`. Older phones only knew of one and don't say: the first, which is
    /// the one they're shown.
    pub fn party_or_first(&self, id: Option<&str>) -> Option<&Party> {
        match id.filter(|id| !id.is_empty()) {
            Some(id) => self.party(id),
            None => self.parties.first(),
        }
    }

    /// Starts a group with us as its leader.
    pub fn create_party(&mut self, name: &str, my_code: &str, now: i64) -> Party {
        let party = Party {
            id: crate::journal::new_id(now),
            name: party_name(name),
            leader: my_code.to_string(),
            members: vec![my_code.to_string()],
            created: now,
            open: true,
            picture: None,
            able: vec![my_code.to_string()],
            names: BTreeMap::new(),
        };
        self.parties.push(party.clone());
        party
    }

    /// As read from a file, or from a computer: the one group an older Wisp kept is the first of
    /// ours.
    pub fn settled(mut self) -> Self {
        let old = std::mem::take(&mut self.party);
        if !self.several && self.parties.is_empty() {
            self.parties = old;
        }
        self
    }

    /// Before the first word to anyone: this Wisp knows several groups. In the ones we started
    /// before there could be, everyone can bring friends now, and someone can take over. Gives the
    /// ones that changed, to tell their members.
    pub fn renew_parties(&mut self, my_code: &str) -> Vec<String> {
        self.several = true;
        let mut renewed = Vec::new();
        for party in &mut self.parties {
            if party.leader == my_code && !party.able.iter().any(|member| member == my_code) {
                party.able.push(my_code.to_string());
                party.open = true;
                renewed.push(party.id.clone());
            }
        }
        renewed
    }

    /// A group we lead as its members should have it, with what everyone's called.
    pub fn roster(&self, id: &str, my_code: &str, my_name: &str) -> Option<Party> {
        let mut party = self.party(id).filter(|party| party.leader == my_code)?.clone();
        for code in party.members.clone() {
            // Their own name, never the nickname we gave them.
            let name = if code == my_code { my_name.to_string() } else { self.friend(&code).map(|friend| friend.profile.name.clone()).unwrap_or_default() };
            let name = clean_name(&name);
            if !name.is_empty() {
                party.names.insert(code, name);
            }
        }
        Some(party)
    }

    /// Asks a friend to a group: gives it as they should get it, or says why not.
    pub fn ask_in(&mut self, id: Option<&str>, code: &str, my_code: &str, my_name: &str) -> Result<Party, String> {
        let party = self.party_or_first(id).cloned().ok_or("Start a group first.")?;
        let friend = self.friend(code).ok_or("You aren't friends with them anymore.")?;
        if party.has(code) {
            return Err(format!("{} is in it already.", friend.shown_name()));
        }
        if party.members.len() >= PARTY_LIMIT {
            return Err(format!("{} is full: {PARTY_LIMIT} people at most.", party.name));
        }
        if party.leader == my_code {
            self.ask_pass(&party.id, code);
            return self.roster(&party.id, my_code, my_name).ok_or_else(|| "Start a group first.".into());
        }
        let leader = self.name_of(&party.leader);
        if !party.open {
            return Err(format!("Only {leader} can invite people to {}.", party.name));
        }
        if !friend.groups {
            return Err(format!("{} needs the newest Wisp before you can bring them in. {leader} can invite them now.", friend.shown_name()));
        }
        self.ask_pass(&party.id, code);
        Ok(party)
    }

    fn ask_pass(&mut self, id: &str, code: &str) {
        self.asked.retain(|pass| !(pass.party_id == id && pass.code == code));
        self.asked.push(Pass { party_id: id.to_string(), code: code.to_string(), name: None });
        if self.asked.len() > PASSES_LIMIT {
            self.asked.remove(0);
        }
    }

    /// Takes an invite: we're in that group now (the app tells everyone in it).
    pub fn join(&mut self, party_id: &str, my_code: &str) -> Option<Party> {
        let index = self.invites.iter().position(|invite| invite.party.id == party_id)?;
        let mut party = self.invites.remove(index).party;
        party.add_member(my_code, None, true);
        self.parties.retain(|known| known.id != party.id);
        self.parties.push(party.clone());
        Some(party)
    }

    /// Changes a group we lead: its name, picture, and whether everyone can bring friends.
    pub fn edit_party(&mut self, id: &str, my_code: &str, name: &str, picture: Option<String>, open: bool) -> Result<(), String> {
        let party = self.parties.iter_mut().find(|party| party.id == id).ok_or("You aren't in that group anymore.")?;
        if party.leader != my_code {
            return Err("Only the group's leader can change it.".into());
        }
        party.name = party_name(name);
        party.picture = picture.map(|picture| clean_id(&picture)).filter(|picture| !picture.is_empty());
        party.open = open;
        Ok(())
    }

    /// Takes someone out of a group we lead.
    pub fn put_out(&mut self, id: &str, code: &str, my_code: &str) -> Result<(), String> {
        let party = self.parties.iter_mut().find(|party| party.id == id).ok_or("You aren't in that group anymore.")?;
        if party.leader != my_code || code == my_code {
            return Err("Only the group's leader can take people out.".into());
        }
        party.drop_member(code);
        self.asked.retain(|pass| !(pass.party_id == id && pass.code == code));
        self.knocking.retain(|pass| !(pass.party_id == id && pass.code == code));
        Ok(())
    }

    /// Leaves a group. If we led it, somebody whose Wisp can takes over; with nobody like that
    /// left, it ends for everyone.
    pub fn leave_party(&mut self, id: Option<&str>, my_code: &str, my_name: &str) -> Option<Leaving> {
        let id = self.party_or_first(id)?.id.clone();
        let party = self.roster(&id, my_code, my_name).or_else(|| self.party(&id).cloned())?;
        self.parties.retain(|known| known.id != id);
        self.asked.retain(|pass| pass.party_id != id);
        self.knocking.retain(|pass| pass.party_id != id);
        let to = party.others(my_code);
        let message = if party.leader == my_code {
            let mut after = party.clone();
            match party.next_leader(my_code) {
                Some(next) => {
                    after.leader = next.clone();
                    after.drop_member(my_code);
                }
                None => after.members.clear(),
            }
            Message::PartyUpdate { party: after }
        } else {
            Message::PartyLeave { party_id: id }
        };
        Some(Leaving { party, to, message })
    }

    /// What changed in our groups since `before`, for each one's chat: which conversation, who it's
    /// about, and the words.
    pub fn party_news(&self, before: &[Party], my_code: &str) -> Vec<(String, String, String)> {
        let mut news = Vec::new();
        for now in &self.parties {
            let Some(then) = before.iter().find(|party| party.id == now.id) else {
                continue;
            };
            let name = |code: &str| match (self.friend(code), then.names.get(code).or_else(|| now.names.get(code))) {
                (None, Some(name)) => name.clone(),
                _ => self.name_of(code),
            };
            let mut say = |code: &str, words: String| news.push((format!("party:{}", now.id), code.to_string(), words));
            for code in now.members.iter().filter(|code| *code != my_code && !then.has(code)) {
                say(code, format!("{} joined", name(code)));
            }
            for code in then.members.iter().filter(|code| *code != my_code && !now.has(code)) {
                say(code, format!("{} isn't in the group anymore", name(code)));
            }
            if now.leader != then.leader {
                say(&now.leader, if now.leader == my_code { "You lead the group now".into() } else { format!("{} leads the group now", name(&now.leader)) });
            }
            if now.name != then.name {
                say(&now.leader, format!("The group is called {} now", now.name));
            }
        }
        news
    }

    /// Lets in someone who was asked and has said yes, whichever we heard first.
    fn let_in(&mut self, party_id: &str, code: &str, name: Option<&str>, my_code: &str) -> Applied {
        self.asked.retain(|pass| !(pass.party_id == party_id && pass.code == code));
        self.knocking.retain(|pass| !(pass.party_id == party_id && pass.code == code));
        let Some(party) = self.parties.iter_mut().find(|party| party.id == party_id) else {
            return Applied::Nothing;
        };
        if party.members.len() >= PARTY_LIMIT {
            return Applied::Nothing;
        }
        party.add_member(code, name, true);
        if party.leader == my_code { Applied::PartyChanged { id: party_id.to_string() } } else { Applied::PartyUpdated }
    }

    /// Marks a message handled; false if it had been already.
    fn first_time(&mut self, id: &str) -> bool {
        if self.seen.iter().any(|seen| seen == id) {
            return false;
        }
        self.seen.push(id.to_string());
        if self.seen.len() > SEEN_LIMIT {
            let extra = self.seen.len() - SEEN_LIMIT;
            self.seen.drain(..extra);
        }
        true
    }

    /// `first_time` for server chat, which only has to last while the other relays' copies come in.
    fn first_time_passing(&mut self, id: &str) -> bool {
        if self.passing.iter().any(|seen| seen == id) {
            return false;
        }
        self.passing.push_back(id.to_string());
        if self.passing.len() > PASSING_LIMIT {
            self.passing.pop_front();
        }
        true
    }

    /// Applies a message from `from` (a friend code) received at `now`. `id` is the message's own
    /// id, so a repeat is ignored. Unknown senders can only send requests.
    pub fn apply(&mut self, id: &str, from: &str, my_code: &str, message: Message, now: i64) -> Applied {
        if from == my_code || self.is_blocked(from) || !(if message.is_server_chat() { self.first_time_passing(id) } else { self.first_time(id) }) {
            return Applied::Nothing;
        }
        let friend = self.is_friend(from);
        match message {
            Message::Request { profile, note } => {
                let profile = profile.cleaned();
                let name = profile.name.clone();
                if friend || self.outgoing.iter().any(|request| request.code == from) {
                    self.outgoing.retain(|request| request.code != from);
                    if !friend {
                        // Not seen yet: they're on once they say so, which they do right after
                        // this, and in the same second (all a wrap's time tells).
                        self.friends.push(Friend::new(from, profile, now, None));
                    }
                    return Applied::BecameFriends { code: from.to_string(), name, reply: true };
                }
                let note = note.map(|note| note.trim().chars().take(NOTE_LIMIT).collect::<String>()).filter(|note| !note.is_empty());
                self.incoming.retain(|request| request.code != from);
                self.incoming.push(FriendRequest { code: from.to_string(), profile, note, at: now });
                Applied::NewRequest { from: from.to_string(), name }
            }
            Message::Accept { profile } => {
                let profile = profile.cleaned();
                let name = profile.name.clone();
                if let Some(known) = self.friends.iter_mut().find(|known| known.code == from) {
                    known.profile = profile;
                    return Applied::Nothing;
                }
                if !self.outgoing.iter().any(|request| request.code == from) {
                    return Applied::Nothing;
                }
                self.outgoing.retain(|request| request.code != from);
                self.incoming.retain(|request| request.code != from);
                self.friends.push(Friend::new(from, profile, now, None));
                Applied::Accepted { code: from.to_string(), name }
            }
            Message::Remove => {
                if !friend && !self.outgoing.iter().any(|request| request.code == from) && !self.incoming.iter().any(|request| request.code == from) {
                    return Applied::Nothing;
                }
                // Groups are apart from who's friends with whom: they stay in the ones we share.
                self.remove(from);
                Applied::Removed { code: from.to_string() }
            }
            Message::Presence { profile, status, hello, availability, note, groups, .. } => {
                let Some(known) = self.friends.iter_mut().find(|known| known.code == from) else {
                    return Applied::Nothing;
                };
                // Relays hand back what they hold in any order (a wrap's time is made up), so an
                // older presence can come after a newer one: it mustn't bring back an old face,
                // status or server list. `now` is the presence's own time here.
                if known.last_seen.is_some_and(|seen| seen >= now) {
                    return Applied::Nothing;
                }
                known.profile = profile.cleaned();
                known.last_seen = Some(now);
                known.groups = groups;
                for party in self.parties.iter_mut().filter(|party| groups && party.leader == my_code && party.has(from)) {
                    party.add_member(from, None, true);
                }
                // Nobody shows as invisible: that's sent as offline.
                let availability = if availability == Availability::Invisible { Availability::Online } else { availability };
                let note = note.map(|note| note.trim().chars().filter(|c| !c.is_control()).take(STATUS_TEXT_LIMIT).collect::<String>()).filter(|note| !note.is_empty());
                Applied::Presence { code: from.to_string(), status, hello, availability, note }
            }
            Message::PartyInvite { party } => {
                let party = party.cleaned();
                // From its leader, or from anyone in it when they can all bring friends.
                let may = party.leader == from || (party.open && party.has(from));
                if !friend || !may || party.id.is_empty() || self.parties.len() >= PARTIES_LIMIT {
                    return Applied::Nothing;
                }
                // Asked back into one we're in already: nothing to decide.
                if self.party(&party.id).is_some() {
                    return Applied::Nothing;
                }
                let (party_id, name) = (party.id.clone(), party.name.clone());
                self.invites.retain(|invite| invite.party.id != party.id);
                self.invites.push(PartyInvite { party, from: from.to_string(), at: now });
                Applied::Invited { from: from.to_string(), party_id, party: name }
            }
            Message::PartyAsked { party_id, code } => {
                let Some(party) = self.party(&party_id).filter(|party| party.has(from) && (party.open || party.leader == from) && !party.has(&code)) else {
                    return Applied::Nothing;
                };
                if self.is_blocked(&code) && party.leader == my_code {
                    return Applied::Nothing;
                }
                if let Some(waiting) = self.knocking.iter().find(|pass| pass.party_id == party_id && pass.code == code).cloned() {
                    return self.let_in(&party_id, &code, waiting.name.as_deref(), my_code);
                }
                self.ask_pass(&party_id, &code);
                Applied::Nothing
            }
            Message::PartyJoin { party_id, name, able } => {
                let Some(party) = self.parties.iter_mut().find(|party| party.id == party_id) else {
                    return Applied::Nothing;
                };
                let leading = party.leader == my_code;
                if party.has(from) {
                    party.add_member(from, name.as_deref(), able);
                    return if leading { Applied::PartyChanged { id: party_id } } else { Applied::Nothing };
                }
                let asked = self.asked.iter().any(|pass| pass.party_id == party_id && pass.code == from);
                // Older Wisps didn't keep who they asked: a friend of the leader's was.
                if asked || (leading && friend) {
                    let applied = self.let_in(&party_id, from, name.as_deref(), my_code);
                    if !able && let Some(party) = self.parties.iter_mut().find(|party| party.id == party_id) {
                        party.able.retain(|member| member != from);
                    }
                    return applied;
                }
                if party.open {
                    self.knocking.retain(|pass| !(pass.party_id == party_id && pass.code == from));
                    self.knocking.push(Pass { party_id, code: from.to_string(), name });
                    if self.knocking.len() > PASSES_LIMIT {
                        self.knocking.remove(0);
                    }
                }
                Applied::Nothing
            }
            Message::PartyUpdate { party } => {
                let party = party.cleaned();
                let Some(index) = self.parties.iter().position(|known| known.id == party.id) else {
                    // An invite we haven't answered gets the new roster too, and goes with the group.
                    if let Some(at) = self.invites.iter().position(|invite| invite.party.id == party.id && invite.party.leader == from) {
                        if party.members.is_empty() {
                            self.invites.remove(at);
                        } else if party.has(my_code) {
                            // Taken on our phone (or our computer), which told them and not us.
                            self.invites.remove(at);
                            self.parties.push(party);
                        } else {
                            self.invites[at].party = party;
                        }
                        return Applied::PartyUpdated;
                    }
                    return Applied::Nothing;
                };
                // Only from whoever leads it, who may name who does next.
                if self.parties[index].leader != from || !(party.leader == from || party.has(&party.leader)) {
                    return Applied::Nothing;
                }
                if !party.has(my_code) {
                    let (id, name, out) = (party.id, self.parties.remove(index).name, !party.members.is_empty());
                    return Applied::PartyEnded { id, name, out };
                }
                let id = party.id.clone();
                let ours = party.leader == my_code;
                self.parties[index] = party;
                if ours {
                    self.parties[index].add_member(my_code, None, true);
                    return Applied::PartyChanged { id };
                }
                Applied::PartyUpdated
            }
            Message::PartyLeave { party_id } => {
                let Some(index) = self.parties.iter().position(|party| party.id == party_id && party.has(from)) else {
                    return Applied::Nothing;
                };
                let party = &mut self.parties[index];
                if party.leader == from {
                    let Some(next) = party.next_leader(from).cloned() else {
                        let name = self.parties.remove(index).name;
                        return Applied::PartyEnded { id: party_id, name, out: false };
                    };
                    party.leader = next;
                }
                party.drop_member(from);
                if party.leader == my_code { Applied::PartyChanged { id: party_id } } else { Applied::PartyUpdated }
            }
            Message::ServerInvite { server } => {
                if !friend {
                    return Applied::Nothing;
                }
                let server = server.cleaned();
                let name = server.name.clone();
                self.server_invites.retain(|invite| !(invite.from == from && invite.server.id == server.id));
                self.server_invites.push(ServerInvite { server, from: from.to_string(), at: now });
                Applied::ServerInvited { from: from.to_string(), server: name }
            }
            Message::JoinRequest { server_id, session, offer, player } => {
                if !friend {
                    return Applied::Nothing;
                }
                Applied::JoinRequested { from: from.to_string(), server_id, session, offer, player }
            }
            Message::JoinAnswer { session, offer, server, error, starting } => {
                if !friend {
                    return Applied::Nothing;
                }
                let error = error.map(|error| error.chars().filter(|c| !c.is_control()).take(NOTE_LIMIT).collect());
                Applied::JoinAnswered { from: from.to_string(), session, offer, server: server.map(ServerCard::cleaned), error, starting }
            }
            Message::Setup { setup, part, parts } => match setup.cleaned() {
                Some(setup) if friend => Applied::SetupArrived { from: from.to_string(), setup, part, parts },
                _ => Applied::Nothing,
            },
            Message::SetupHave { id, rev, following } if friend => Applied::SetupAnswered { from: from.to_string(), id, rev, following },
            Message::SetupEnded { id } if friend => Applied::SetupEnded { from: from.to_string(), id },
            Message::SetupHave { .. } | Message::SetupEnded { .. } => Applied::Nothing,
            Message::JoinReport { server_id, report } => {
                if !friend {
                    return Applied::Nothing;
                }
                Applied::JoinReported { from: from.to_string(), server_id, report: clean_report(report) }
            }
            Message::ServerRole { server_id, server_name, role, powers } => {
                if !friend {
                    return Applied::Nothing;
                }
                let server_id = clean_id(&server_id);
                let server: String = server_name.chars().filter(|c| !c.is_control()).take(NAME_LIMIT).collect();
                let had = self.moderating.iter().position(|known| known.host == from && known.server_id == server_id);
                match role.map(|role| role.chars().filter(|c| !c.is_control()).take(NAME_LIMIT).collect::<String>()) {
                    Some(role) => {
                        // The host's Wisp says it again now and then, in case it got lost.
                        if had.is_some_and(|index| {
                            let known = &self.moderating[index];
                            known.server_name == server && known.role == role && known.powers == powers
                        }) {
                            return Applied::Nothing;
                        }
                        let since = had.map_or(now, |index| self.moderating[index].since);
                        if let Some(index) = had {
                            self.moderating.remove(index);
                        }
                        self.moderating.push(Moderating { host: from.to_string(), server_id, server_name: server.clone(), role: role.clone(), powers, since });
                        Applied::RoleGiven { from: from.to_string(), server, role }
                    }
                    None => match had {
                        Some(index) => {
                            self.moderating.remove(index);
                            Applied::RoleTaken { from: from.to_string(), server }
                        }
                        None => Applied::Nothing,
                    },
                }
            }
            Message::Moderate { server_id, session, action } => {
                if !friend {
                    return Applied::Nothing;
                }
                Applied::ModerateRequested { from: from.to_string(), server_id, session, action }
            }
            Message::ModerateAnswer { session, view, error } => {
                if !friend {
                    return Applied::Nothing;
                }
                let error = error.map(|error| error.chars().filter(|c| !c.is_control()).take(NOTE_LIMIT).collect());
                Applied::ModerateAnswered { from: from.to_string(), session, view: view.map(ModView::cleaned), error }
            }
            Message::ServerChatWatch { server_id, after, open } => {
                let server_id = clean_id(&server_id);
                if !friend || server_id.is_empty() {
                    return Applied::Nothing;
                }
                Applied::ServerChatWatched { from: from.to_string(), server_id, after: after.map(|id| clean_id(&id)).filter(|id| !id.is_empty()), open }
            }
            Message::ServerChatLines { server_id, lines, player, refused, quiet, proof } => {
                let server_id = clean_id(&server_id);
                if !friend || server_id.is_empty() {
                    return Applied::Nothing;
                }
                // The newest ones, should there be more than anyone's Wisp sends.
                let extra = lines.len().saturating_sub(SERVER_CHAT_LINES);
                let lines = lines.into_iter().skip(extra).filter_map(clean_chat_line).collect();
                // A phone player's name starts with a dot.
                let player = player.map(|name| name.chars().enumerate().filter(|(at, c)| c.is_ascii_alphanumeric() || *c == '_' || (*at == 0 && *c == '.')).map(|(_, c)| c).take(16).collect::<String>()).filter(|name| !name.is_empty());
                let proof = proof.filter(|proof| (1..=8).contains(&proof.len()) && proof.bytes().all(|byte| byte.is_ascii_digit()));
                Applied::ServerChatArrived { from: from.to_string(), server_id, lines, player, refused: clean_reason(refused), quiet: clean_reason(quiet), proof }
            }
            Message::ServerChatSay { server_id, id, text } => {
                let (server_id, id, text) = (clean_id(&server_id), clean_id(&id), crate::server_chat::say::clean(&text));
                if !friend || server_id.is_empty() || id.is_empty() || text.is_empty() {
                    return Applied::Nothing;
                }
                Applied::ServerChatSaying { from: from.to_string(), server_id, id, text }
            }
            Message::ServerChatSaid { server_id, id, line, error } => {
                let (server_id, id) = (clean_id(&server_id), clean_id(&id));
                if !friend || server_id.is_empty() || id.is_empty() {
                    return Applied::Nothing;
                }
                Applied::ServerChatAnswered { from: from.to_string(), server_id, id, line: line.and_then(clean_chat_line), error: clean_reason(error) }
            }
            Message::Chat { id: message_id, party_id, text, reply_to, sent } => {
                let text = clean_chat(&text);
                if text.is_empty() {
                    return Applied::Nothing;
                }
                let Some(conversation) = self.conversation_with(from, party_id.as_deref()) else {
                    return Applied::Nothing;
                };
                Applied::Chat { from: from.to_string(), conversation, text, id: message_id.map(|id| clean_id(&id)).filter(|id| !id.is_empty()), reply_to: reply_to.map(|id| clean_id(&id)).filter(|id| !id.is_empty()), sent }
            }
            Message::Receipt { ids, party_id, read } => {
                let Some(conversation) = self.conversation_with(from, party_id.as_deref()) else {
                    return Applied::Nothing;
                };
                let ids: Vec<String> = ids.iter().take(RECEIPT_IDS).map(|id| clean_id(id)).filter(|id| !id.is_empty()).collect();
                if ids.is_empty() {
                    return Applied::Nothing;
                }
                Applied::Receipt { from: from.to_string(), conversation, ids, read }
            }
            Message::Typing { party_id } => match self.conversation_with(from, party_id.as_deref()) {
                Some(conversation) => Applied::Typing { from: from.to_string(), conversation },
                None => Applied::Nothing,
            },
        }
    }

    /// The conversation a chat, receipt or typing from `from` belongs to: a group's (only from
    /// someone in it with us) or theirs alone (only from a friend).
    fn conversation_with(&self, from: &str, party_id: Option<&str>) -> Option<String> {
        match party_id {
            Some(party_id) => {
                self.party(party_id).filter(|party| party.has(from)).map(|party| format!("party:{}", party.id))
            }
            None => self.is_friend(from).then(|| format!("friend:{from}")),
        }
    }
}

/// A message id as it's kept: short, plain characters only.
fn clean_id(id: &str) -> String {
    id.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':')).take(80).collect()
}

/// Characters that show nothing and change how what's around them reads: they turn the writing
/// direction, or hide between letters to pass one name off as another.
fn is_trick(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
}

/// A line of a server's chat as a host sent it, fit to keep and show. None when nothing is left.
fn clean_chat_line(line: crate::server_chat::ChatLine) -> Option<crate::server_chat::ChatLine> {
    let id = clean_id(&line.id);
    // Usually a Minecraft name, but a plugin's chat may only show a nickname.
    let player = line.player.trim().chars().filter(|c| !c.is_control() && *c != '§' && !is_trick(*c)).take(48).collect::<String>().trim().to_string();
    let text = crate::server_chat::say::clean(&line.text);
    if id.is_empty() || player.is_empty() || text.is_empty() {
        return None;
    }
    // Dates past what the interface can show would break it.
    let at = line.at.clamp(0, 8_640_000_000_000_000);
    Some(crate::server_chat::ChatLine { id, player, text, at, sent_as: line.sent_as.map(|id| clean_id(&id)).filter(|id| !id.is_empty()), ..line })
}

/// Why a host said no, as it's shown.
fn clean_reason(reason: Option<String>) -> Option<String> {
    reason.map(|reason| reason.trim().chars().filter(|c| !c.is_control() && !is_trick(*c)).take(REASON_LIMIT).collect::<String>().trim().to_string()).filter(|reason| !reason.is_empty())
}

/// Chat text as it's kept and shown: trimmed, no control characters but line breaks, not too long.
pub fn clean_chat(text: &str) -> String {
    text.trim().chars().filter(|c| *c == '\n' || !c.is_control()).take(CHAT_TEXT_LIMIT).collect::<String>().trim().to_string()
}

/// How far one of our own messages has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Delivery {
    /// On its way to the relays.
    Sending,
    /// At least one relay has it: it reaches them when their Wisp next connects.
    Sent,
    /// No relay took it; it can be sent again.
    Failed,
}

/// What a line in a conversation is: a message, or a card for something that happened.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum ChatKind {
    #[default]
    Text,
    /// An invite to a server, shown where it was sent or received.
    ServerInvite { server: ServerCard },
    /// An invite to a party.
    PartyInvite { party_id: String, party_name: String },
    /// Something that happened ("You're friends now"), told by Wisp.
    Notice,
}

/// One chat message, sent or received.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    /// The sender's friend code.
    pub from: String,
    pub text: String,
    /// Unix milliseconds, when it was written.
    pub at: i64,
    #[serde(default, skip_serializing_if = "is_text")]
    pub kind: ChatKind,
    /// Our own messages: how far they've got.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<Delivery>,
    /// Who it reached (friend codes), and who read it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub delivered_to: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_by: Vec<String>,
    /// The message it answers, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

fn is_text(kind: &ChatKind) -> bool {
    *kind == ChatKind::Text
}

impl ChatMessage {
    /// A message as it arrives, or a card.
    pub fn new(id: impl Into<String>, from: impl Into<String>, text: impl Into<String>, at: i64) -> Self {
        Self { id: id.into(), from: from.into(), text: text.into(), at, kind: ChatKind::Text, delivery: None, delivered_to: Vec::new(), read_by: Vec::new(), reply_to: None }
    }

    /// One of ours, on its way.
    pub fn outgoing(id: impl Into<String>, from: impl Into<String>, text: impl Into<String>, at: i64) -> Self {
        Self { delivery: Some(Delivery::Sending), ..Self::new(id, from, text, at) }
    }
}

/// How far apart two friends' clocks may be for what they say to still land in the right place.
const CLOCKS_APART: i64 = 2 * 60 * 1000;

/// Every conversation's messages ("party:<id>" or "friend:<code>"), and when each was last read.
/// Kept apart from the rest of the friends data, which is saved far more often.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatLog {
    pub conversations: std::collections::HashMap<String, Vec<ChatMessage>>,
    pub read: std::collections::HashMap<String, i64>,
}

impl ChatLog {
    /// Adds a message in time order; false if it was already there. A friend's first words stay below
    /// "You're friends now", even when their clock runs a little behind ours.
    pub fn add(&mut self, conversation: &str, mut message: ChatMessage) -> bool {
        let messages = self.conversations.entry(conversation.to_string()).or_default();
        if messages.iter().any(|known| known.id == message.id) {
            return false;
        }
        if conversation.starts_with("friend:") && message.kind != ChatKind::Notice {
            let told = messages.iter().rfind(|known| known.kind == ChatKind::Notice).map(|notice| notice.at);
            message.at = told.filter(|told| (message.at..message.at + CLOCKS_APART).contains(told)).unwrap_or(message.at);
        }
        let at = messages.partition_point(|known| known.at <= message.at);
        messages.insert(at, message);
        if messages.len() > CHAT_KEPT {
            let extra = messages.len() - CHAT_KEPT;
            messages.drain(..extra);
        }
        true
    }

    pub fn messages(&self, conversation: &str) -> &[ChatMessage] {
        self.conversations.get(conversation).map_or(&[], Vec::as_slice)
    }

    /// Messages from others since the conversation was last read.
    pub fn unread(&self, conversation: &str, me: &str) -> usize {
        self.unread_messages(conversation, me).count()
    }

    /// The messages from others not read yet.
    pub fn unread_messages<'a>(&'a self, conversation: &str, me: &'a str) -> impl Iterator<Item = &'a ChatMessage> + 'a {
        let read = self.read.get(conversation).copied().unwrap_or(0);
        self.messages(conversation).iter().filter(move |message| message.from != me && message.at > read && message.kind != ChatKind::Notice)
    }

    /// Changes one of our messages (how far it got); false when it isn't there.
    pub fn set_delivery(&mut self, conversation: &str, id: &str, delivery: Delivery) -> bool {
        let Some(message) = self.conversations.get_mut(conversation).and_then(|messages| messages.iter_mut().find(|message| message.id == id)) else {
            return false;
        };
        message.delivery = Some(delivery);
        true
    }

    /// `from` got (or read) these messages of ours. Returns how many changed.
    pub fn receipt(&mut self, conversation: &str, ids: &[String], from: &str, read: bool) -> usize {
        let Some(messages) = self.conversations.get_mut(conversation) else {
            return 0;
        };
        let mut changed = 0;
        for message in messages.iter_mut().filter(|message| ids.contains(&message.id) && message.from != from) {
            // A receipt means a relay had it, whatever we thought.
            if message.delivery != Some(Delivery::Sent) {
                message.delivery = Some(Delivery::Sent);
            }
            let mut touched = false;
            if !message.delivered_to.iter().any(|code| code == from) {
                message.delivered_to.push(from.to_string());
                touched = true;
            }
            if read && !message.read_by.iter().any(|code| code == from) {
                message.read_by.push(from.to_string());
                touched = true;
            }
            changed += usize::from(touched);
        }
        changed
    }

    /// Our messages that didn't go (or never finished going), oldest first.
    pub fn undelivered(&self, me: &str) -> Vec<(String, ChatMessage)> {
        let mut found: Vec<(String, ChatMessage)> = self
            .conversations
            .iter()
            .flat_map(|(conversation, messages)| messages.iter().filter(|message| message.from == me && matches!(message.delivery, Some(Delivery::Failed | Delivery::Sending))).map(move |message| (conversation.clone(), message.clone())))
            .collect();
        found.sort_by_key(|(_, message)| message.at);
        found
    }

    pub fn get(&self, conversation: &str, id: &str) -> Option<&ChatMessage> {
        self.messages(conversation).iter().find(|message| message.id == id)
    }

    /// Takes one of our failed messages away.
    pub fn delete(&mut self, conversation: &str, id: &str) -> bool {
        let Some(messages) = self.conversations.get_mut(conversation) else {
            return false;
        };
        let before = messages.len();
        messages.retain(|message| message.id != id);
        messages.len() != before
    }

    pub fn mark_read(&mut self, conversation: &str, now: i64) {
        self.read.insert(conversation.to_string(), now);
    }

    /// Forgets a conversation (a friend removed, a party over).
    pub fn forget(&mut self, conversation: &str) {
        self.conversations.remove(conversation);
        self.read.remove(conversation);
    }
}

pub struct ChatStore {
    path: PathBuf,
}

impl ChatStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { path: dir.into().join("chat.json") }
    }

    pub fn load(&self) -> ChatLog {
        std::fs::read(&self.path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Saves atomically, readable only by this user.
    pub fn save(&self, log: &ChatLog) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(&temp, serde_json::to_vec(log).map_err(std::io::Error::other)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(temp, &self.path)
    }
}

/// A short form of a friend code for showing before a name is known: "npub1abc…wxyz".
pub fn short_code(code: &str) -> String {
    if code.len() <= 16 {
        return code.to_string();
    }
    format!("{}…{}", &code[..9], &code[code.len() - 4..])
}

/// A join report as it came, trimmed and without control characters in what's shown.
pub fn clean_report(report: crate::netlog::JoinReport) -> crate::netlog::JoinReport {
    let clean = |text: &str| -> String { text.chars().map(|c| if c.is_control() && c != '\n' { ' ' } else { c }).take(2000).collect() };
    let mut report = report.trimmed();
    for text in [&mut report.player, &mut report.joined, &mut report.how, &mut report.wisp, &mut report.error, &mut report.cause.title, &mut report.cause.detail] {
        *text = clean(text);
    }
    for fix in [&mut report.cause.player_fix, &mut report.cause.host_fix].into_iter().flatten() {
        *fix = clean(fix);
    }
    for step in &mut report.steps {
        step.text = clean(&step.text);
        step.area = clean(&step.area);
    }
    report
}

/// How long a message lasts on the relays: requests and invites a month, presence a quarter of an
/// hour, and what only matters for a moment (joining, typing) a few minutes.
pub fn lifetime(message: &Message) -> Duration {
    match message {
        Message::Presence { .. } => Duration::from_secs(15 * 60),
        // Only useful for the minute or two someone waits to join.
        Message::JoinRequest { .. } | Message::JoinAnswer { .. } | Message::Moderate { .. } | Message::ModerateAnswer { .. } => Duration::from_secs(10 * 60),
        // Whoever asked has gone on, or asks again.
        Message::ServerChatWatch { .. } | Message::ServerChatLines { .. } | Message::ServerChatSay { .. } | Message::ServerChatSaid { .. } => Duration::from_secs(10 * 60),
        Message::Typing { .. } => Duration::from_secs(60),
        Message::Receipt { .. } | Message::JoinReport { .. } => Duration::from_secs(7 * 24 * 60 * 60),
        _ => Duration::from_secs(30 * 24 * 60 * 60),
    }
}

/// Wraps a message for one friend (see `lifetime` for how long relays keep it).
pub fn wrap(keys: &Keys, to: &PublicKey, message: &Message) -> Result<Event, SocialError> {
    let content = serde_json::to_string(message).map_err(|error| SocialError::Other(error.to_string()))?;
    wrap_text(keys, to, RUMOR_KIND, content, lifetime(message))
}

/// Wraps text of one of Wisp's inner kinds for one reader; relays drop it after `lasts`.
pub fn wrap_text(keys: &Keys, to: &PublicKey, kind: u16, content: String, lasts: Duration) -> Result<Event, SocialError> {
    let rumor = EventBuilder::new(Kind::Custom(kind), content).finalize_unsigned(keys.public_key());
    // The wrap's own time is backdated at random (up to two days) to hide when it was sent, and
    // the builder counts expiry from that, which would expire presence before it's sent. So the
    // expiry is set here, from now.
    let expires = Timestamp::from_secs(Timestamp::now().as_secs() + lasts.as_secs());
    GiftWrapBuilder::new(*to, rumor)
        .extra_tags([Tag::expiration(expires)])
        .finalize(keys)
        .map_err(|error| SocialError::Other(error.to_string()))
}

/// A message unwrapped: its id, who sent it (verified), when they wrote it (Unix ms), and what.
pub struct Received {
    pub id: String,
    pub from: PublicKey,
    pub at: i64,
    pub message: Message,
}

/// When a chat message (or a presence) was sent: the sender's own milliseconds when they agree with the wrap's
/// second (anything else, the wrap's second), so messages a moment apart keep their order.
pub fn chat_time(wrap_at: i64, sent: Option<i64>) -> i64 {
    sent.filter(|sent| (wrap_at..wrap_at + 1000).contains(sent)).unwrap_or(wrap_at)
}

/// Opens a gift wrap meant for us. None if it isn't one of Wisp's.
pub fn unwrap(keys: &Keys, event: &Event) -> Option<Received> {
    let opened = unwrap_text(keys, event, RUMOR_KIND)?;
    let message: Message = serde_json::from_str(&opened.content).ok()?;
    let at = if let Message::Presence { sent, .. } = &message { chat_time(opened.at, *sent) } else { opened.at };
    Some(Received { id: opened.id, from: opened.from, at, message })
}

/// A wrap opened: its id, who sent it (verified), when they wrote it (Unix ms), and its text.
pub struct Opened {
    pub id: String,
    pub from: PublicKey,
    pub at: i64,
    pub content: String,
}

/// Opens a gift wrap meant for us that holds `kind`.
pub fn unwrap_text(keys: &Keys, event: &Event, kind: u16) -> Option<Opened> {
    if event.kind != Kind::GiftWrap {
        return None;
    }
    let UnwrappedGift { sender, rumor } = UnwrappedGift::from_gift_wrap(keys, event).ok()?;
    if rumor.kind != Kind::Custom(kind) {
        return None;
    }
    let id = rumor.id.map(|id| id.to_hex()).unwrap_or_else(|| format!("{}:{}", sender.to_hex(), rumor.created_at.as_secs()));
    Some(Opened { id, from: sender, at: rumor.created_at.as_secs() as i64 * 1000, content: rumor.content })
}

/// What sending something came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sent {
    /// Relays that said they have it by the time `publish` returned (others may follow).
    pub relays: usize,
}

/// Publishes an event on a client's relays, each on its own: done as soon as one says it has it
/// (the rest finish in the background), and an error only when none does. A relay that's slow to
/// answer no longer holds up the others, and a send nobody took is no longer taken for sent.
pub async fn publish_on(client: &nostr_sdk::prelude::Client, relays: &[String], event: &Event) -> Result<Sent, SocialError> {
    use futures_util::StreamExt as _;
    let mut sends = futures_util::stream::FuturesUnordered::new();
    for relay in relays {
        let (client, event, relay) = (client.clone(), event.clone(), relay.clone());
        sends.push(tokio::spawn(async move {
            // By the relay itself: a send through the client holds on to all of them, and one
            // that's down would keep the client from closing until it's given up on.
            let there = match client.relay(relay.as_str()).await {
                Ok(Some(there)) => there,
                _ => return Err(format!("{relay}: isn't one of ours")),
            };
            if !there.status().is_connected() {
                there.wait_for_connection(SEND_WITHIN).await;
            }
            match tokio::time::timeout(SEND_WITHIN + Duration::from_secs(1), there.send_event(&event).ok_timeout(SEND_WITHIN)).await {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(error)) => Err(format!("{relay}: {error}")),
                Err(_) => Err(format!("{relay}: no answer")),
            }
        }));
    }
    let mut failures = Vec::new();
    while let Some(result) = sends.next().await {
        match result {
            Ok(Ok(())) => {
                // The others keep going on their own.
                let rest = sends.len();
                tokio::spawn(async move { while sends.next().await.is_some() {} });
                return Ok(Sent { relays: relays.len() - rest - failures.len() });
            }
            Ok(Err(failure)) => failures.push(failure),
            Err(error) => failures.push(error.to_string()),
        }
    }
    Err(SocialError::NotDelivered(failures.first().cloned().unwrap_or_else(|| "no relays".into())))
}

/// Waits until most of a client's relays are there, or a moment after the first one is. Not for all
/// of them: one that's down would hold everything up every time.
pub(crate) async fn enough_relays(client: &nostr_sdk::prelude::Client) {
    let started = std::time::Instant::now();
    let mut first = None;
    while started.elapsed() < CONNECT_WITHIN {
        let relays = client.relays().await;
        let here = relays.values().filter(|relay| relay.status().is_connected()).count();
        if here * 2 > relays.len() || (here > 0 && first.get_or_insert_with(std::time::Instant::now).elapsed() > OTHERS_WITHIN) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Looks something up: asks each relay that's there on its own, and once one has it, gives the
/// others a moment more. An error only when none answered.
pub(crate) async fn ask_relays(client: &nostr_sdk::prelude::Client, filter: &Filter, within: Duration) -> Result<Vec<Event>, String> {
    let mut asks = tokio::task::JoinSet::new();
    for relay in client.relays().await.into_values().filter(|relay| relay.status().is_connected()) {
        let filter = filter.clone();
        asks.spawn(async move { relay.fetch_events(filter).timeout(within).await.map_err(|error| error.to_string()) });
    }
    let mut until = tokio::time::Instant::now() + within;
    let (mut found, mut problem) = (Vec::new(), Some("no relay is there".to_string()));
    while let Ok(Some(answer)) = tokio::time::timeout_at(until, asks.join_next()).await {
        match answer {
            Ok(Ok(events)) => {
                problem = None;
                if !events.is_empty() {
                    until = until.min(tokio::time::Instant::now() + OTHERS_WITHIN);
                }
                found.extend(events);
            }
            Ok(Err(why)) => problem = problem.map(|_| why),
            Err(_) => {}
        }
    }
    problem.map_or(Ok(found), Err)
}

/// Listens on one relay from when it's there, however late that is.
async fn listen_on(relay: nostr_sdk::prelude::Relay, filter: Filter) {
    use nostr_sdk::prelude::RelayStatus;
    loop {
        relay.wait_for_connection(Duration::from_secs(60)).await;
        let status = relay.status();
        // From then on the client asks it again by itself after every reconnect.
        if matches!(status, RelayStatus::Shutdown | RelayStatus::Terminated | RelayStatus::Banned) || (status.is_connected() && relay.subscribe(filter.clone()).await.is_ok()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// The relay connection: listens for gift wraps addressed to us and sends ours.
pub struct Net {
    client: nostr_sdk::prelude::Client,
    keys: Keys,
    relays: Vec<String>,
    listening: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Net {
    fn drop(&mut self) {
        self.listening.iter().for_each(tokio::task::JoinHandle::abort);
    }
}

impl Net {
    /// Connects to the relays (waiting a moment for most of them) and asks each for wraps addressed to
    /// us from the last few days (wraps carry a randomised time up to two days back, so the window
    /// is wide; repeats are dropped by `SocialData::apply`). Take `notifications` before the first
    /// message arrives.
    pub async fn connect(keys: Keys, relays: &[String]) -> Result<(Self, Notifications), SocialError> {
        // Two TLS backends are compiled in; rustls needs telling which to use (once per process).
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let client = nostr_sdk::prelude::Client::new();
        let notifications = client.notifications();
        let mut added = Vec::new();
        for relay in relays {
            if client.add_relay(relay.as_str()).await.is_ok() {
                added.push(relay.clone());
            }
        }
        if added.is_empty() {
            return Err(SocialError::Other("none of the relays could be added".into()));
        }
        client.connect().await;
        let since = Timestamp::from_secs(Timestamp::now().as_secs().saturating_sub(3 * 24 * 60 * 60));
        let filter = Filter::new().kind(Kind::GiftWrap).pubkey(keys.public_key()).since(since);
        let listening = client.relays().await.into_values().map(|relay| tokio::spawn(listen_on(relay, filter.clone()))).collect();
        enough_relays(&client).await;
        Ok((Self { client, keys, relays: added, listening }, notifications))
    }

    /// Wraps and sends a message: done once a relay has it.
    pub async fn send(&self, to: &PublicKey, message: &Message) -> Result<Sent, SocialError> {
        let event = wrap(&self.keys, to, message)?;
        self.publish(&event).await
    }

    /// Sends an event already made (a wrap sent again goes out unchanged, so it's seen once). If
    /// no relay takes it, waits for them to reconnect and tries once more.
    pub async fn publish(&self, event: &Event) -> Result<Sent, SocialError> {
        match publish_on(&self.client, &self.relays, event).await {
            Ok(sent) => Ok(sent),
            Err(_) => {
                self.client.connect().await;
                enough_relays(&self.client).await;
                publish_on(&self.client, &self.relays, event).await
            }
        }
    }

    pub fn keys(&self) -> &Keys {
        &self.keys
    }

    pub fn client(&self) -> &nostr_sdk::prelude::Client {
        &self.client
    }

    pub fn relays(&self) -> &[String] {
        &self.relays
    }

    /// How many relays are connected right now.
    pub async fn connected(&self) -> usize {
        self.client.relays().await.values().filter(|relay| relay.status().is_connected()).count()
    }

    pub async fn shutdown(&self) {
        self.client.shutdown().await;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn messages_a_moment_apart_keep_their_order_and_a_wild_clock_is_ignored() {
        assert_eq!(chat_time(9_000, Some(9_420)), 9_420);
        assert_eq!(chat_time(9_000, Some(9_000)), 9_000);
        assert_eq!(chat_time(9_000, Some(10_000)), 9_000, "not within the wrap's second");
        assert_eq!(chat_time(9_000, Some(1)), 9_000);
        assert_eq!(chat_time(9_000, None), 9_000);
        // Two sent in one second, arriving the wrong way round, still land in order.
        let mut log = ChatLog::default();
        log.add("c", ChatMessage::new("b", "them", "second", chat_time(9_000, Some(9_700))));
        log.add("c", ChatMessage::new("a", "them", "first", chat_time(9_000, Some(9_200))));
        assert_eq!(log.messages("c").iter().map(|message| message.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    use super::*;

    fn profile(name: &str) -> Profile {
        Profile { name: name.into(), face: None }
    }

    #[test]
    fn wraps_and_unwraps_only_for_the_receiver() {
        let (alice, bob, eve) = (Keys::generate(), Keys::generate(), Keys::generate());
        let message = Message::Request { profile: profile("Alice"), note: Some("hi!".into()) };
        let wrapped = wrap(&alice, &bob.public_key(), &message).unwrap();
        // The outside names only Bob, and was signed by a throwaway key, not Alice's.
        assert_eq!(wrapped.kind, Kind::GiftWrap);
        assert_ne!(wrapped.pubkey, alice.public_key());
        let received = unwrap(&bob, &wrapped).unwrap();
        assert_eq!(received.from, alice.public_key());
        assert_eq!(received.message, message);
        assert!(unwrap(&eve, &wrapped).is_none());
    }

    /// Wisps that hear each other: what each sends reaches the others, in order.
    struct Room {
        people: Vec<(&'static str, SocialData)>,
        sent: usize,
    }

    impl Room {
        fn new(codes: &[&'static str], friends: &[(usize, usize)]) -> Self {
            let mut people: Vec<_> = codes.iter().map(|code| (*code, SocialData::default())).collect();
            for (one, other) in friends {
                for (a, b) in [(*one, *other), (*other, *one)] {
                    let code = codes[b];
                    people[a].1.friends.push(Friend { groups: true, ..Friend::new(code, profile(&code[5..]), 1, None) });
                }
            }
            Self { people, sent: 0 }
        }

        fn of(&mut self, code: &str) -> &mut SocialData {
            &mut self.people.iter_mut().find(|(known, _)| *known == code).unwrap().1
        }

        /// Sends, and whatever a leader answers with goes on too.
        fn send(&mut self, from: &str, to: &[String], message: Message) -> Vec<Applied> {
            let mut all = Vec::new();
            for code in to {
                self.sent += 1;
                let id = format!("w{}", self.sent);
                let applied = self.of(code).apply(&id, from, code, message.clone(), 10);
                if let Applied::PartyChanged { id } = &applied {
                    let party = self.of(code).roster(id, code, &code[5..]).unwrap();
                    let others = party.others(code);
                    self.send(code, &others, Message::PartyUpdate { party });
                }
                all.push(applied);
            }
            all
        }

        fn ask(&mut self, from: &'static str, id: &str, who: &'static str) -> Result<(), String> {
            let party = self.of(from).ask_in(Some(id), who, from, &from[5..])?;
            self.send(from, &party.others(from), Message::PartyAsked { party_id: id.into(), code: who.into() });
            self.send(from, &[who.to_string()], Message::PartyInvite { party });
            Ok(())
        }

        fn join(&mut self, who: &'static str, id: &str) {
            let party = self.of(who).join(id, who).unwrap();
            self.send(who, &party.others(who), Message::PartyJoin { party_id: id.into(), name: Some(who[5..].into()), able: true });
        }

        fn leave(&mut self, who: &'static str, id: &str) -> Vec<Applied> {
            let leaving = self.of(who).leave_party(Some(id), who, &who[5..]).unwrap();
            self.send(who, &leaving.to, leaving.message)
        }

        fn members(&mut self, who: &str, id: &str) -> Vec<String> {
            self.of(who).party(id).map(|party| party.members.iter().map(|code| code[5..].to_string()).collect()).unwrap_or_default()
        }
    }

    const ANA: &str = "npub1ana";
    const BO: &str = "npub1bo";
    const CY: &str = "npub1cy";
    const DEE: &str = "npub1dee";

    #[test]
    fn several_groups_and_anyone_brings_friends() {
        // Cy only knows Bo; Dee only knows Ana.
        let mut room = Room::new(&[ANA, BO, CY, DEE], &[(0, 1), (1, 2), (0, 3)]);
        let build = room.of(ANA).create_party("Build night", ANA, 1).id;
        let mine = room.of(BO).create_party("  Bo's\u{202e} cave ", BO, 2);
        assert_eq!(mine.name, "Bo's cave");
        room.ask(ANA, &build, BO).unwrap();
        room.join(BO, &build);
        assert_eq!(room.of(BO).parties.len(), 2, "joining one keeps the other");
        assert_eq!(room.members(ANA, &build), ["ana", "bo"]);

        // Bo doesn't lead it, and brings Cy, whom Ana has never met.
        room.ask(BO, &build, CY).unwrap();
        room.join(CY, &build);
        for who in [ANA, BO, CY] {
            assert_eq!(room.members(who, &build), ["ana", "bo", "cy"], "{who}");
        }
        assert_eq!(room.of(ANA).name_of(CY), "cy");
        assert_eq!(room.of(CY).name_of(ANA), "ana");
        let chat = |id: &str| Message::Chat { id: None, party_id: Some(id.into()), text: "hi".into(), reply_to: None, sent: None };
        assert!(matches!(&room.send(CY, &[ANA.into()], chat(&build))[0], Applied::Chat { conversation, .. } if *conversation == format!("party:{build}")));
        assert_eq!(room.send(CY, &[BO.into()], chat(&mine.id))[0], Applied::Nothing, "only its members write in it");

        // Nobody walks in without being asked, and a stranger's invite is nothing.
        room.send(DEE, &[BO.into()], Message::PartyJoin { party_id: build.clone(), name: None, able: true });
        assert_eq!(room.members(BO, &build).len(), 3);
        let fake = Party { leader: DEE.into(), members: vec![DEE.into()], ..room.of(ANA).party(&build).unwrap().clone() };
        assert_eq!(room.send(DEE, &[CY.into()], Message::PartyUpdate { party: fake.clone() })[0], Applied::Nothing);
        assert_eq!(room.send(DEE, &[CY.into()], Message::PartyInvite { party: fake })[0], Applied::Nothing);
        // Once she's asked, the wait is over, whichever came first.
        room.ask(ANA, &build, DEE).unwrap();
        assert_eq!(room.members(BO, &build), ["ana", "bo", "cy", "dee"]);

        // Closed: only Ana brings people. She can take them out too, and Cy hears it.
        room.of(ANA).edit_party(&build, ANA, "Night shift", Some("tea".into()), false).unwrap();
        assert!(room.of(BO).edit_party(&build, BO, "Mine", None, true).is_err());
        room.of(ANA).put_out(&build, DEE, ANA).unwrap();
        let party = room.of(ANA).roster(&build, ANA, "ana").unwrap();
        room.send(ANA, &[BO.into(), CY.into()], Message::PartyUpdate { party });
        let known = room.of(BO).party(&build).unwrap().clone();
        assert_eq!((known.name.as_str(), known.picture.as_deref(), known.open, known.members.len()), ("Night shift", Some("tea"), false, 3));
        assert_eq!(room.ask(BO, &build, CY).unwrap_err(), "cy is in it already.");
        room.of(BO).friends.push(Friend::new(DEE, profile("dee"), 1, None));
        assert_eq!(room.ask(BO, &build, DEE).unwrap_err(), "Only ana can invite people to Night shift.");
    }

    #[test]
    fn a_group_outlives_its_leader() {
        let mut room = Room::new(&[ANA, BO, CY], &[(0, 1), (0, 2)]);
        let id = room.of(ANA).create_party("Crew", ANA, 1).id;
        for who in [BO, CY] {
            room.ask(ANA, &id, who).unwrap();
            room.join(who, &id);
        }
        let before = room.of(CY).parties.clone();
        room.leave(ANA, &id);
        assert!(room.of(ANA).parties.is_empty());
        let news: Vec<String> = room.of(CY).party_news(&before, CY).into_iter().map(|(_, _, words)| words).collect();
        assert_eq!(news, ["ana isn't in the group anymore", "bo leads the group now"]);
        for who in [BO, CY] {
            assert_eq!(room.members(who, &id), ["bo", "cy"]);
            assert_eq!(room.of(who).party(&id).unwrap().leader, BO, "the one who's been in it longest");
        }
        // Bo's Wisp sends word of itself as leader, which is what an older one goes by.
        assert!(room.of(BO).roster(&id, BO, "bo").is_some());
        room.leave(BO, &id);
        assert_eq!(room.members(CY, &id), ["cy"]);
        assert_eq!(room.of(CY).party(&id).unwrap().leader, CY);

        // With nobody whose Wisp can, it ends, as it always did.
        let mut room = Room::new(&[ANA, BO], &[(0, 1)]);
        let id = room.of(ANA).create_party("Crew", ANA, 1).id;
        room.ask(ANA, &id, BO).unwrap();
        room.of(BO).join(&id, BO).unwrap();
        room.send(BO, &[ANA.into()], Message::PartyJoin { party_id: id.clone(), name: None, able: false });
        assert_eq!(room.leave(ANA, &id), [Applied::PartyEnded { id, name: "Crew".into(), out: false }]);
        assert!(room.of(BO).parties.is_empty());
    }

    #[test]
    fn the_one_party_from_before_stays() {
        let old = r#"{"enabled":true,"secret":"abc","party":{"id":"1-a","name":"Old crew","leader":"npub1ana","members":["npub1ana","npub1bo"],"created":5}}"#;
        let mut data = serde_json::from_str::<SocialData>(old).unwrap().settled();
        assert_eq!(data.secret.as_deref(), Some("abc"));
        assert_eq!(data.parties[0].name, "Old crew");
        assert!(!data.parties[0].open);
        assert_eq!(data.clone().renew_parties(BO), Vec::<String>::new(), "only its leader's Wisp changes it");
        assert_eq!(data.renew_parties(ANA), ["1-a"]);
        assert!(data.parties[0].open && data.renew_parties(ANA).is_empty());
        let again = |data: &SocialData| serde_json::from_str::<SocialData>(&serde_json::to_string(data).unwrap()).unwrap().settled();
        assert_eq!(again(&data).parties, data.parties);
        // What older phones are told doesn't bring back a group we've left.
        let left = SocialData { party: data.parties.clone(), parties: vec![], ..data.clone() };
        assert!(again(&left).parties.is_empty());
        assert_eq!(serde_json::to_value(&left).unwrap()["party"]["name"], "Old crew", "as older phones read it");
        // None, or one nobody can read: everything else is still there.
        for party in ["null", "{}", "[1]", "\"x\""] {
            let data: SocialData = serde_json::from_str::<SocialData>(&format!(r#"{{"secret":"abc","party":{party}}}"#)).unwrap().settled();
            assert_eq!((data.secret.as_deref(), data.parties.len()), (Some("abc"), 0), "{party}");
        }
        // An older phone doesn't say which: the first, the one it's shown.
        data.create_party("Second", ANA, 9);
        assert_eq!(data.party_or_first(None).unwrap().name, "Old crew");
        assert_eq!(data.leave_party(None, ANA, "ana").unwrap().party.name, "Old crew");
        assert_eq!(data.parties.len(), 1);
    }

    #[test]
    fn requests_accepts_presence_and_parties() {
        let (alice, bob) = ("npub1alice", "npub1bob");
        let mut a = SocialData::default();
        let mut b = SocialData::default();

        // Alice asks Bob; Bob sees a request; Bob accepts; Alice gets the accept.
        a.request(bob, alice, 1).unwrap();
        assert!(matches!(a.request(alice, alice, 1), Err(SocialError::OwnCode)));
        let applied = b.apply("m1", alice, bob, Message::Request { profile: profile("Alice\n\u{7}"), note: Some("  play?  ".into()) }, 2);
        assert_eq!(applied, Applied::NewRequest { from: alice.into(), name: "Alice".into() });
        assert_eq!(b.incoming[0].note.as_deref(), Some("play?"));
        // The same wrap from a second relay changes nothing.
        assert_eq!(b.apply("m1", alice, bob, Message::Request { profile: profile("Alice"), note: None }, 2), Applied::Nothing);
        b.accept(alice, 3).unwrap();
        assert!(b.is_friend(alice));
        assert_eq!(a.apply("m2", bob, alice, Message::Accept { profile: profile("Bob") }, 4), Applied::Accepted { code: bob.into(), name: "Bob".into() });
        assert!(a.is_friend(bob) && a.outgoing.is_empty());
        // An accept nobody asked for is ignored.
        assert_eq!(a.apply("m3", "npub1mallory", alice, Message::Accept { profile: profile("M") }, 4), Applied::Nothing);
        assert!(!a.is_friend("npub1mallory"));

        // Presence only counts from friends.
        let playing = Status::Playing { label: Some("Fabric 26.3".into()), world: Some("Island".into()), since: 5 };
        assert!(matches!(a.apply("m4", bob, alice, Message::Presence { profile: profile("Bob"), status: playing.clone(), hosting: vec![], hello: false, availability: Availability::Online, note: None, sent: None, groups: false }, 6), Applied::Presence { .. }));
        assert_eq!(a.friends[0].last_seen, Some(6));
        assert_eq!(a.apply("m5", "npub1stranger", alice, Message::Presence { profile: profile("S"), status: playing, hosting: vec![], hello: false, availability: Availability::Online, note: None, sent: None, groups: false }, 6), Applied::Nothing);

        // Alice starts a group and invites Bob; Bob joins; Alice adds him and tells everyone.
        let party = a.create_party("Build night", alice, 7);
        assert_eq!(b.apply("m6", alice, bob, Message::PartyInvite { party: party.clone() }, 8), Applied::Invited { from: alice.into(), party_id: party.id.clone(), party: "Build night".into() });
        let joined = b.join(&party.id, bob).unwrap();
        assert_eq!(joined.members, vec![alice.to_string(), bob.to_string()]);
        // An older Wisp only says which one it joined.
        let join: Message = serde_json::from_value(serde_json::json!({ "type": "party-join", "partyId": party.id })).unwrap();
        assert_eq!(a.apply("m7", bob, alice, join, 9), Applied::PartyChanged { id: party.id.clone() });
        let roster = a.roster(&party.id, alice, "Alice").unwrap();
        assert_eq!(roster.members.len(), 2);
        assert_eq!(roster.names[bob], "Bob");
        assert_eq!(b.apply("m8", alice, bob, Message::PartyUpdate { party: roster.clone() }, 10), Applied::PartyUpdated);
        // Only the leader's word counts for the roster.
        assert_eq!(b.apply("m9", "npub1other", bob, Message::PartyUpdate { party: roster.clone() }, 10), Applied::Nothing);
        // Bob leaves; Alice drops him. Then Alice ends it for Bob by leaving.
        assert_eq!(a.apply("m10", bob, alice, Message::PartyLeave { party_id: party.id.clone() }, 11), Applied::PartyChanged { id: party.id.clone() });
        assert_eq!(a.party(&party.id).unwrap().members, vec![alice.to_string()]);
        b.parties[0].able.clear();
        assert_eq!(b.apply("m11", alice, bob, Message::PartyLeave { party_id: party.id.clone() }, 12), Applied::PartyEnded { id: party.id.clone(), name: "Build night".into(), out: false });
        assert!(b.parties.is_empty());

        // Removing someone ends the friendship on both sides.
        assert_eq!(b.apply("m12", alice, bob, Message::Remove, 13), Applied::Removed { code: alice.into() });
        assert!(!b.is_friend(alice));
    }

    fn card(id: &str) -> ServerCard {
        ServerCard {
            id: id.into(),
            name: " Build\u{7} night ".into(),
            game_version: "26.3".into(),
            loader: "fabric".into(),
            loader_version: Some("0.20.1".into()),
            online: true,
            starting: false,
            players: 1,
            max_players: 10,
            mods: 40,
            software: None,
            skin_key: None,
            phones: None,
        }
    }

    #[test]
    fn roles_come_from_friends_and_moderation_goes_both_ways() {
        use crate::hosting::roles::Power;
        let (alice, bob, eve) = ("npub1alice", "npub1bob", "npub1eve");
        let mut b = SocialData { friends: vec![Friend::new(alice, profile("Alice"), 1, None)], ..Default::default() };
        let given = Message::ServerRole { server_id: "build".into(), server_name: "Build\u{7}".into(), role: Some("Moderator".into()), powers: vec![Power::Kick] };
        assert_eq!(b.apply("r1", alice, bob, given.clone(), 5), Applied::RoleGiven { from: alice.into(), server: "Build".into(), role: "Moderator".into() });
        assert_eq!(b.moderating.len(), 1);
        assert_eq!(b.apply("r2", eve, bob, given.clone(), 6), Applied::Nothing, "only friends hand out roles");
        // The host's Wisp repeats it when we come online: nothing new, so nothing to announce.
        assert_eq!(b.apply("r2b", alice, bob, given, 7), Applied::Nothing);
        assert_eq!(b.moderating.len(), 1);
        // A changed role keeps when it was first given.
        b.apply("r3", alice, bob, Message::ServerRole { server_id: "build".into(), server_name: "Build".into(), role: Some("Admin".into()), powers: vec![Power::Operator] }, 9);
        assert_eq!((b.moderating.len(), b.moderating[0].role.as_str(), b.moderating[0].since), (1, "Admin", 5));
        assert_eq!(b.apply("r4", alice, bob, Message::ServerRole { server_id: "build".into(), server_name: "Build".into(), role: None, powers: vec![] }, 10), Applied::RoleTaken { from: alice.into(), server: "Build".into() });
        assert!(b.moderating.is_empty());

        let asked = b.apply("m1", alice, bob, Message::Moderate { server_id: "build".into(), session: "s1".into(), action: ModAction::Kick { name: "Steve".into() } }, 11);
        assert!(matches!(asked, Applied::ModerateRequested { ref action, .. } if *action == ModAction::Kick { name: "Steve".into() }));
        assert_eq!(b.apply("m2", eve, bob, Message::Moderate { server_id: "build".into(), session: "s2".into(), action: ModAction::Stop }, 11), Applied::Nothing);
        let view = ModView { name: "Build".into(), state: "running".into(), players: vec!["Ste\u{1b}ve".into()], max_players: 10, role: "Moderator".into(), powers: vec![Power::Kick], whitelist: vec![], banned: vec![], console: vec![], phones: false };
        let answered = b.apply("m3", alice, bob, Message::ModerateAnswer { session: "s1".into(), view: Some(view), error: None }, 12);
        let Applied::ModerateAnswered { view: Some(view), .. } = answered else { panic!("answered") };
        assert_eq!(view.players, vec!["Steve"], "the host's words are cleaned");

        // Removing a friend forgets their servers.
        b.apply("r5", alice, bob, Message::ServerRole { server_id: "build".into(), server_name: "Build".into(), role: Some("Admin".into()), powers: vec![] }, 13);
        b.remove(alice);
        assert!(b.moderating.is_empty());
    }

    #[test]
    fn server_chat_comes_only_from_friends_and_is_cleaned() {
        use crate::server_chat::ChatLine;
        let (alice, bob, eve) = ("npub1alice", "npub1bob", "npub1eve");
        let mut b = SocialData { friends: vec![Friend::new(alice, profile("Alice"), 1, None), Friend::new(eve, profile("Eve"), 1, None)], ..Default::default() };
        let line = |id: &str, player: &str, text: &str| ChatLine { id: id.into(), player: player.into(), text: text.into(), at: 5, action: false, wisp: true, sent_as: Some("my id\n".into()) };
        let watch = Message::ServerChatWatch { server_id: "cozy isles/..".into(), after: Some("line 1".into()), open: true };
        let lines = Message::ServerChatLines { server_id: "isles".into(), lines: vec![line("a", "Alex", "hi\u{7}")], player: Some("Al ex§c_1\u{202e}".into()), refused: Some(" \n".into()), quiet: Some(format!("No\u{202e}pe{}", "e".repeat(400))), proof: None };
        let say = Message::ServerChatSay { server_id: "isles".into(), id: "w\u{1b}1".into(), text: "  hello\nthere ".into() };
        let said = Message::ServerChatSaid { server_id: "isles".into(), id: "w1".into(), line: Some(line("a", "Alex", "hi")), error: None };

        assert_eq!(b.apply("s1", alice, bob, watch.clone(), 5), Applied::ServerChatWatched { from: alice.into(), server_id: "cozyisles".into(), after: Some("line1".into()), open: true });
        let clean = ChatLine { sent_as: Some("myid".into()), ..line("a", "Alex", "hi") };
        let Applied::ServerChatArrived { from, server_id, lines: got, player, refused, quiet, proof } = b.apply("s2", alice, bob, lines.clone(), 5) else { panic!("arrived") };
        assert_eq!((from.as_str(), server_id.as_str(), got, player.as_deref(), refused), (alice, "isles", vec![clean.clone()], Some("Alexc_1"), None));
        assert_eq!(proof, None, "only digits");
        assert!(quiet.is_some_and(|quiet| quiet.starts_with("Nopee") && quiet.chars().count() == 200));
        let Applied::ServerChatSaying { from, id, text, .. } = b.apply("s3", alice, bob, say.clone(), 5) else { panic!("saying") };
        assert_eq!((from.as_str(), id.as_str(), text), (alice, "w1", crate::server_chat::say::clean("  hello\nthere ")));
        assert_eq!(b.apply("s4", alice, bob, said.clone(), 5), Applied::ServerChatAnswered { from: alice.into(), server_id: "isles".into(), id: "w1".into(), line: Some(clean), error: None });

        // Strangers and blocked people aren't heard, and each copy counts once.
        b.block(eve, 6);
        for (n, message) in [watch, lines, say, said].into_iter().enumerate() {
            assert_eq!(b.apply(&format!("t{n}"), "npub1stranger", bob, message.clone(), 7), Applied::Nothing);
            assert_eq!(b.apply(&format!("u{n}"), eve, bob, message.clone(), 7), Applied::Nothing);
            assert_eq!(b.apply(&format!("s{}", n + 1), alice, bob, message.clone(), 7), Applied::Nothing);
            assert_eq!(lifetime(&message), Duration::from_secs(600));
        }
        // Nothing to say, or about nothing.
        for message in [
            Message::ServerChatSay { server_id: "isles".into(), id: "w2".into(), text: " \n§ ".into() },
            Message::ServerChatSay { server_id: "isles".into(), id: "  ".into(), text: "hi".into() },
            Message::ServerChatWatch { server_id: "//".into(), after: None, open: false },
        ] {
            assert_eq!(b.apply(&format!("{message:?}"), alice, bob, message, 8), Applied::Nothing);
        }
    }

    #[test]
    fn a_hosts_lines_are_kept_few_and_fit_to_show() {
        use crate::server_chat::ChatLine;
        let line = |id: &str, player: &str, text: &str| ChatLine { id: id.into(), player: player.into(), text: text.into(), at: 5, action: true, wisp: false, sent_as: None };
        // As it came, and the name and text shown (None: dropped).
        for (came, shown) in [
            (line("a", "Alex", "waves"), Some(("Alex", "waves"))),
            (line("a", " §4[Admin]§r ~Alex\u{202e}\u{200b}\n ", "x"), Some(("4[Admin]r ~Alex", "x"))),
            (line("a", "Алекс the Great", "x"), Some(("Алекс the Great", "x"))),
            (line("a", "Alex", "\u{1b}\n"), None),
            (line("a", "\u{200f}§", "x"), None),
            (line("?!", "Alex", "x"), None),
        ] {
            let cleaned = clean_chat_line(came.clone());
            assert_eq!(cleaned.as_ref().map(|line| (line.player.as_str(), line.text.as_str())), shown, "{came:?}");
            assert!(cleaned.is_none_or(|line| line.action && line.sent_as.is_none()));
        }
        assert_eq!(clean_chat_line(line("a", &"n".repeat(500), "x")).unwrap().player.len(), 48);
        assert_eq!(clean_chat_line(line("a", "Alex", &"n".repeat(5000))).unwrap().text.len(), crate::server_chat::TEXT_LIMIT);
        assert_eq!(clean_chat_line(ChatLine { at: i64::MAX, ..line("a", "Alex", "x") }).unwrap().at, 8_640_000_000_000_000);
        let mut b = SocialData { friends: vec![Friend::new("npub1alice", profile("Alice"), 1, None)], ..Default::default() };
        let many = Message::ServerChatLines { server_id: "s".into(), lines: (0..250).map(|n| line(&n.to_string(), "Alex", "x")).collect(), player: None, refused: None, quiet: None, proof: None };
        let Applied::ServerChatArrived { lines, .. } = b.apply("m", "npub1alice", "npub1bob", many, 5) else { panic!("arrived") };
        assert_eq!((lines.len(), lines[0].id.as_str(), lines[99].id.as_str()), (100, "150", "249"), "the newest");
    }

    #[test]
    fn a_long_chat_doesnt_make_old_requests_count_twice() {
        let (alice, bob) = ("npub1alice", "npub1bob");
        let mut b = SocialData { friends: vec![Friend::new(alice, profile("Alice"), 1, None)], ..Default::default() };
        let invite = Message::ServerInvite { server: card("build") };
        assert!(matches!(b.apply("invite", alice, bob, invite.clone(), 5), Applied::ServerInvited { .. }));
        let lines = Message::ServerChatLines { server_id: "s".into(), lines: vec![], player: None, refused: None, quiet: None, proof: None };
        for n in 0..3 * SEEN_LIMIT {
            assert_ne!(b.apply(&format!("lines-{n}"), alice, bob, lines.clone(), 6), Applied::Nothing);
        }
        assert_eq!(b.apply(&format!("lines-{}", 3 * SEEN_LIMIT - 1), alice, bob, lines, 6), Applied::Nothing);
        assert_eq!(b.apply("invite", alice, bob, invite, 7), Applied::Nothing);
        assert_eq!((b.seen.len(), b.passing.len()), (1, PASSING_LIMIT));
        assert!(!serde_json::to_string(&b).unwrap().contains("lines-"), "and it isn't saved");
    }

    #[test]
    fn a_message_a_newer_wisp_sends_is_passed_over() {
        let (alice, bob) = (Keys::generate(), Keys::generate());
        let sent = |content: &str| {
            let rumor = EventBuilder::new(Kind::Custom(RUMOR_KIND), content).finalize_unsigned(alice.public_key());
            unwrap(&bob, &GiftWrapBuilder::new(bob.public_key(), rumor).finalize(&alice).unwrap()).map(|received| received.message)
        };
        assert_eq!(sent(r#"{"type":"something-new","serverId":"s"}"#), None);
        assert_eq!(sent("not even JSON"), None);
        // New fields in a message we do know are left out, and the ones that may be missing are.
        assert_eq!(sent(r#"{"type":"server-chat-watch","serverId":"s","colour":"red"}"#), Some(Message::ServerChatWatch { server_id: "s".into(), after: None, open: false }));
        assert_eq!(sent(r#"{"type":"server-chat-lines","serverId":"s","lines":[{"id":"a","player":"Alex","text":"hi","at":5,"new":1}]}"#).map(|message| matches!(message, Message::ServerChatLines { lines, .. } if lines.len() == 1)), Some(true));
    }

    #[test]
    fn server_invites_join_requests_and_chat() {
        let (alice, bob, eve) = ("npub1alice", "npub1bob", "npub1eve");
        let mut b = SocialData { friends: vec![Friend::new(alice, profile("Alice"), 1, None)], ..Default::default() };
        // Invites and asks only count from friends.
        assert_eq!(b.apply("i1", alice, bob, Message::ServerInvite { server: card("build") }, 5), Applied::ServerInvited { from: alice.into(), server: "Build night".into() });
        assert_eq!(b.server_invites.len(), 1);
        assert_eq!(b.apply("i2", alice, bob, Message::ServerInvite { server: card("build") }, 6), Applied::ServerInvited { from: alice.into(), server: "Build night".into() });
        assert_eq!(b.server_invites.len(), 1, "a second invite to the same server replaces the first");
        assert_eq!(b.apply("i3", eve, bob, Message::ServerInvite { server: card("x") }, 6), Applied::Nothing);
        let offer = crate::tunnel::Offer { candidates: vec!["192.168.1.2:5000".into()], fingerprint: "ab".repeat(32), doors: Vec::new() };
        let asked = b.apply("j1", alice, bob, Message::JoinRequest { server_id: "build".into(), session: "s1".into(), offer: offer.clone(), player: None }, 7);
        assert!(matches!(asked, Applied::JoinRequested { ref server_id, .. } if server_id == "build"));
        assert_eq!(b.apply("j2", eve, bob, Message::JoinRequest { server_id: "build".into(), session: "s2".into(), offer, player: None }, 7), Applied::Nothing);
        let answered = b.apply("j3", alice, bob, Message::JoinAnswer { session: "s1".into(), offer: None, server: None, error: Some("It isn't running\n".into()), starting: false }, 8);
        assert_eq!(answered, Applied::JoinAnswered { from: alice.into(), session: "s1".into(), offer: None, server: None, error: Some("It isn't running".into()), starting: false });

        // Chat: from friends directly, and from people in our party.
        assert_eq!(b.apply("c1", alice, bob, Message::Chat { id: None, reply_to: None, party_id: None, text: "  hi\u{1b}[31m  ".into(), sent: Some(9_500) }, 9), Applied::Chat { from: alice.into(), conversation: format!("friend:{alice}"), text: "hi[31m".into(), id: None, reply_to: None, sent: Some(9_500) });
        assert_eq!(b.apply("c2", eve, bob, Message::Chat { id: None, reply_to: None, party_id: None, text: "hello?".into(), sent: None }, 9), Applied::Nothing);
        b.parties = vec![Party { id: "p".into(), name: "P".into(), leader: alice.into(), members: vec![alice.into(), bob.into(), eve.into()], created: 1, open: false, picture: None, able: vec![], names: Default::default() }];
        assert_eq!(b.apply("c3", eve, bob, Message::Chat { id: None, reply_to: None, party_id: Some("p".into()), text: "party time".into(), sent: None }, 10), Applied::Chat { from: eve.into(), conversation: "party:p".into(), text: "party time".into(), id: None, reply_to: None, sent: None });
        assert_eq!(b.apply("c4", eve, bob, Message::Chat { id: None, reply_to: None, party_id: Some("other".into()), text: "x".into(), sent: None }, 10), Applied::Nothing);
        assert_eq!(b.apply("c5", alice, bob, Message::Chat { id: None, reply_to: None, party_id: None, text: "   ".into(), sent: None }, 10), Applied::Nothing);
        // Removing a friend drops their server invites.
        b.remove(alice);
        assert!(b.server_invites.is_empty());

        // A presence from an older Wisp (no servers in it) still reads.
        let old: Message = serde_json::from_str(r#"{"type":"presence","profile":{"name":"Old"},"status":{"state":"online"}}"#).unwrap();
        assert_eq!(old, Message::Presence { profile: profile("Old"), status: Status::Online, hosting: vec![], hello: false, availability: Availability::Online, note: None, sent: None, groups: false });
    }

    #[test]
    fn a_friends_first_words_stay_below_the_line_that_says_you_are_friends() {
        let mut log = ChatLog::default();
        let notice = |at| ChatMessage { kind: ChatKind::Notice, ..ChatMessage::new(format!("n{at}"), "me", "You're friends now", at) };
        log.add("friend:a", ChatMessage::new("old", "a", "from before", 1_000));
        log.add("friend:a", notice(1_000_000));
        // Their clock is a second behind, and they write twice.
        log.add("friend:a", ChatMessage::new("m1", "a", "hey", 999_100));
        log.add("friend:a", ChatMessage::new("m2", "a", "hello?", 999_400));
        log.add("friend:a", ChatMessage::new("late", "a", "sent long before", 700_000));
        assert_eq!(log.messages("friend:a").iter().map(|message| message.id.as_str()).collect::<Vec<_>>(), ["old", "late", "n1000000", "m1", "m2"]);
        // A party's notices are about other people: the times stand.
        log.add("party:p", notice(1_000_000));
        log.add("party:p", ChatMessage::new("m1", "a", "hey", 999_100));
        assert_eq!(log.messages("party:p")[0].id, "m1");
    }

    #[test]
    fn chat_logs_keep_order_and_count_unread() {
        let mut log = ChatLog::default();
        let message = |id: &str, from: &str, at: i64| ChatMessage::new(id, from, id, at);
        assert!(log.add("party:p", message("b", "npub1bob", 20)));
        assert!(log.add("party:p", message("a", "npub1alice", 10)));
        assert!(!log.add("party:p", message("a", "npub1alice", 10)), "the same message twice is kept once");
        assert_eq!(log.messages("party:p").iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(log.unread("party:p", "npub1alice"), 1);
        log.mark_read("party:p", 20);
        assert_eq!(log.unread("party:p", "npub1alice"), 0);
        for n in 0..1100 {
            log.add("friend:x", message(&n.to_string(), "npub1x", n));
        }
        assert_eq!(log.messages("friend:x").len(), 1000);
        assert_eq!(log.messages("friend:x")[0].id, "100");
        log.forget("party:p");
        assert!(log.messages("party:p").is_empty());
        assert_eq!(clean_chat("  two\nlines\r\n "), "two\nlines");
    }

    #[test]
    fn asking_each_other_makes_friends_and_codes_parse() {
        let (alice, bob) = ("npub1alice", "npub1bob");
        let mut a = SocialData::default();
        a.request(bob, alice, 1).unwrap();
        // Bob asked at the same time: that's a yes.
        assert_eq!(
            a.apply("x", bob, alice, Message::Request { profile: profile("Bob"), note: None }, 2),
            Applied::BecameFriends { code: bob.into(), name: "Bob".into(), reply: true }
        );
        assert!(a.is_friend(bob));

        let keys = Keys::generate();
        let code = code_of(&keys.public_key());
        assert!(code.starts_with("npub1"));
        assert_eq!(parse_code(&format!("  nostr:{code} ")).unwrap(), keys.public_key());
        assert_eq!(parse_code(&keys.public_key().to_hex()).unwrap(), keys.public_key());
        assert!(matches!(parse_code("not a code"), Err(SocialError::BadCode)));
        assert_eq!(short_code(&code).chars().count(), 14);

        let dir = std::env::temp_dir().join(format!("wisp-social-{}", std::process::id()));
        let store = SocialStore::new(&dir);
        let mut data = store.load();
        assert!(data.share_activity && data.read_receipts && data.relays.len() == DEFAULT_RELAYS.len());
        let first = data.keys();
        store.save(&data).unwrap();
        assert_eq!(store.load().keys().public_key(), first.public_key());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_older_presence_arriving_late_changes_nothing() {
        let alice = "npub1alice";
        let mut data = SocialData { friends: vec![Friend::new(alice, profile("Alice"), 1, None)], ..Default::default() };
        let face = |which: &str| Profile { name: "Alice".into(), face: Some(format!("data:image/png;base64,{which}")) };
        let up = Message::Presence { profile: face("NEW"), status: Status::Online, hosting: vec![], hello: false, availability: Availability::Online, note: None, sent: None, groups: false };
        assert!(matches!(data.apply("p2", alice, "npub1me", up, 200), Applied::Presence { .. }));
        // Sent before it, handed back by a relay after it.
        let stale = Message::Presence { profile: face("OLD"), status: Status::Offline, hosting: vec![], hello: false, availability: Availability::Online, note: None, sent: None, groups: false };
        assert_eq!(data.apply("p1", alice, "npub1me", stale, 100), Applied::Nothing);
        assert_eq!(data.friends[0].profile, face("NEW"));
        assert_eq!(data.friends[0].last_seen, Some(200));
    }

    #[test]
    fn blocked_people_are_never_heard_and_cant_be_asked() {
        let (alice, bob, me) = ("npub1alice", "npub1bob", "npub1me");
        let mut data = SocialData { friends: vec![Friend::new(alice, profile("Alice"), 1, None)], ..Default::default() };
        data.incoming.push(FriendRequest { code: bob.into(), profile: profile("Bob"), note: None, at: 1 });
        assert!(data.block(alice, 5), "Alice was a friend, so the app tells her");
        assert!(!data.block(bob, 6), "Bob only asked");
        assert!(!data.is_friend(alice) && data.incoming.is_empty());
        assert_eq!(data.blocked.iter().map(|blocked| blocked.name.as_str()).collect::<Vec<_>>(), ["Alice", "Bob"]);
        // Nothing they send counts, requests included.
        assert_eq!(data.apply("b1", bob, me, Message::Request { profile: profile("Bob"), note: None }, 7), Applied::Nothing);
        assert!(data.incoming.is_empty());
        assert!(matches!(data.request(bob, me, 8), Err(SocialError::Blocked)));
        data.unblock(bob);
        assert_eq!(data.apply("b2", bob, me, Message::Request { profile: profile("Bob"), note: None }, 9), Applied::NewRequest { from: bob.into(), name: "Bob".into() });
    }

    #[test]
    fn nicknames_favourites_mutes_and_status_text() {
        let alice = "npub1alice";
        let mut data = SocialData { friends: vec![Friend::new(alice, profile("Alice"), 1, None)], ..Default::default() };
        assert!(data.set_nickname(alice, "  Al\u{7}  "));
        assert_eq!(data.name_of(alice), "Al");
        assert!(data.set_nickname(alice, "   "));
        assert_eq!(data.name_of(alice), "Alice");
        assert!(!data.set_nickname("npub1nobody", "x"));
        assert_eq!(data.name_of("npub1nobodyatallreally"), short_code("npub1nobodyatallreally"));
        assert!(data.set_favorite(alice, true) && data.set_muted(alice, true));
        assert!(data.friends[0].favorite && data.friends[0].muted);
        data.set_status_text(&"x".repeat(200));
        assert_eq!(data.status_text.as_ref().map(String::len), Some(STATUS_TEXT_LIMIT));
        data.set_status_text("  ");
        assert_eq!(data.status_text, None);
        // Older saved data reads with receipts on.
        let old: SocialData = serde_json::from_str(r#"{"enabled":true,"friends":[{"code":"npub1a","profile":{"name":"A"},"since":1}]}"#).unwrap();
        assert!(old.read_receipts && !old.friends[0].favorite && old.friends[0].nickname.is_none());
    }

    #[test]
    fn receipts_and_typing_only_count_where_they_belong() {
        let (alice, eve, me) = ("npub1alice", "npub1eve", "npub1me");
        let mut data = SocialData { friends: vec![Friend::new(alice, profile("Alice"), 1, None)], ..Default::default() };
        let receipt = |ids: &[&str], read| Message::Receipt { ids: ids.iter().map(|id| id.to_string()).collect(), party_id: None, read };
        assert_eq!(
            data.apply("r1", alice, me, receipt(&["m1", "bad id!"], true), 2),
            Applied::Receipt { from: alice.into(), conversation: format!("friend:{alice}"), ids: vec!["m1".into(), "badid".into()], read: true }
        );
        assert_eq!(data.apply("r2", eve, me, receipt(&["m1"], false), 2), Applied::Nothing);
        assert_eq!(data.apply("r3", alice, me, receipt(&[], false), 2), Applied::Nothing);
        assert_eq!(data.apply("t1", alice, me, Message::Typing { party_id: None }, 3), Applied::Typing { from: alice.into(), conversation: format!("friend:{alice}") });
        assert_eq!(data.apply("t2", alice, me, Message::Typing { party_id: Some("nope".into()) }, 3), Applied::Nothing);
        // A chat carries the sender's id, so receipts can name it.
        let chat = Message::Chat { id: Some("m-42".into()), party_id: None, text: "hey".into(), reply_to: Some("m-41".into()), sent: Some(42) };
        assert_eq!(data.apply("c1", alice, me, chat, 4), Applied::Chat { from: alice.into(), conversation: format!("friend:{alice}"), text: "hey".into(), id: Some("m-42".into()), reply_to: Some("m-41".into()), sent: Some(42) });
        // Presence carries away/busy and a note; invisible never shows as such.
        let presence = |availability| Message::Presence { profile: profile("Alice"), status: Status::Online, hosting: vec![], hello: false, availability, note: Some(" brb ".into()), sent: None, groups: false };
        assert!(matches!(data.apply("p1", alice, me, presence(Availability::Busy), 5), Applied::Presence { availability: Availability::Busy, note: Some(ref note), .. } if note == "brb"));
        assert!(matches!(data.apply("p2", alice, me, presence(Availability::Invisible), 6), Applied::Presence { availability: Availability::Online, .. }));
        // An older Wisp's chat (no id) still reads.
        let old: Message = serde_json::from_str(r#"{"type":"chat","partyId":null,"text":"hi"}"#).unwrap();
        assert_eq!(old, Message::Chat { id: None, party_id: None, text: "hi".into(), reply_to: None, sent: None });
    }

    #[test]
    fn our_messages_move_from_sending_to_read() {
        let (me, alice, bob) = ("npub1me", "npub1alice", "npub1bob");
        let mut log = ChatLog::default();
        log.add("party:p", ChatMessage::outgoing("m1", me, "one", 1));
        log.add("party:p", ChatMessage::outgoing("m2", me, "two", 2));
        log.add("party:p", ChatMessage::new("t1", alice, "theirs", 3));
        assert_eq!(log.undelivered(me).len(), 2);
        assert!(log.set_delivery("party:p", "m1", Delivery::Sent));
        assert!(log.set_delivery("party:p", "m2", Delivery::Failed));
        assert!(!log.set_delivery("party:p", "nope", Delivery::Sent));
        assert_eq!(log.undelivered(me).iter().map(|(_, message)| message.id.as_str()).collect::<Vec<_>>(), ["m2"]);
        // Alice got both; Bob read one. A receipt for a failed one means a relay had it after all.
        assert_eq!(log.receipt("party:p", &["m1".into(), "m2".into()], alice, false), 2);
        assert_eq!(log.receipt("party:p", &["m1".into()], bob, true), 1);
        assert_eq!(log.receipt("party:p", &["m1".into()], bob, true), 0, "the same receipt twice changes nothing");
        assert_eq!(log.receipt("party:p", &["t1".into()], alice, true), 0, "nobody signs for their own message");
        let first = log.get("party:p", "m1").unwrap();
        assert_eq!((first.delivered_to.len(), first.read_by.as_slice()), (2, [bob.to_string()].as_slice()));
        assert_eq!(log.get("party:p", "m2").unwrap().delivery, Some(Delivery::Sent));
        assert!(log.undelivered(me).is_empty());
        // Cards don't count as unread; deleting takes a message away.
        log.add("party:p", ChatMessage { kind: ChatKind::Notice, ..ChatMessage::new("n1", alice, "Alice joined", 4) });
        assert_eq!(log.unread("party:p", me), 1);
        assert!(log.delete("party:p", "m2") && !log.delete("party:p", "m2"));
        // Saved and read back the same, with older logs (no kinds or delivery) still reading.
        let text = serde_json::to_string(&log).unwrap();
        assert_eq!(serde_json::from_str::<ChatLog>(&text).unwrap().messages("party:p"), log.messages("party:p"));
        let old: ChatLog = serde_json::from_str(r#"{"conversations":{"friend:x":[{"id":"a","from":"x","text":"hi","at":1}]}}"#).unwrap();
        assert_eq!(old.messages("friend:x")[0].kind, ChatKind::Text);
    }

    #[test]
    fn relays_settle_on_wisps_list_without_retired_ones() {
        let saved = vec!["wss://relay.damus.io".to_string(), "wss://nos.lol/".to_string(), "wss://my.relay".to_string(), "http://nope".to_string()];
        let relays = settled_relays(&saved);
        assert!(!relays.iter().any(|relay| relay.contains("damus")));
        assert_eq!(relays.iter().filter(|relay| *relay == "wss://nos.lol").count(), 1);
        assert_eq!(relays.last().map(String::as_str), Some("wss://my.relay"));
        assert_eq!(relays.len(), DEFAULT_RELAYS.len() + 1);
        assert_eq!(settled_relays(&[]), DEFAULT_RELAYS.map(String::from).to_vec());
    }

    #[tokio::test]
    async fn a_send_nobody_takes_is_an_error_not_a_success() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let client = nostr_sdk::prelude::Client::new();
        // Nothing listens here: the relay can't be reached, so nothing took it.
        let relay = "ws://127.0.0.1:9".to_string();
        client.add_relay(relay.as_str()).await.unwrap();
        client.connect().await;
        let keys = Keys::generate();
        let event = wrap(&keys, &Keys::generate().public_key(), &Message::Remove).unwrap();
        assert!(matches!(publish_on(&client, &[relay], &event).await, Err(SocialError::NotDelivered(_))));
        assert_eq!(lifetime(&Message::Typing { party_id: None }), Duration::from_secs(60));
    }
}
