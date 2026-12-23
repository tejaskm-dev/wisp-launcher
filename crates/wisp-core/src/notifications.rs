//! Notifications: what happened while you weren't looking (a friend request, a message, an
//! invite, your server crashing), kept in a list you can go back to, and the rules for when one
//! also pops up (inside Wisp, or as a desktop notification when Wisp isn't in front).
//!
//! The rules are pure, so they're tested here; the app supplies what's going on (is the window
//! focused, is a game running, which conversation is open) and shows the alerts.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The most kept: older ones fall off.
const KEPT: usize = 200;
const TITLE_LIMIT: usize = 120;
const BODY_LIMIT: usize = 400;

/// What kind of thing it's about, for the settings that turn each on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    /// Someone wants to be friends, or accepted.
    FriendRequests,
    /// Chat messages.
    Messages,
    /// Party and server invites.
    Invites,
    /// A friend came online or started hosting.
    FriendActivity,
    /// Your own servers: started, stopped, crashed, someone joined.
    Servers,
    /// Joining a server: how it went, when it took a while.
    Joining,
    /// Wisp itself: updates, sync.
    System,
}

/// Where clicking it takes you.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "to", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Target {
    Friends,
    /// A conversation ("friend:<code>" or "party:<id>").
    Conversation { conversation: String },
    /// Requests waiting for an answer.
    Requests,
    /// A server hosted here.
    HostedServer { server_id: String },
    /// An instance's page.
    Instance { instance_id: String },
    /// Any page by its id.
    Page { page: String },
}

/// A button on a notification, done without opening anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Action {
    AcceptFriend { code: String },
    DeclineFriend { code: String },
    JoinParty { party_id: String },
    JoinServer { code: String, server_id: String },
    OpenChat { conversation: String },
    /// Makes an instance that follows a friend's.
    GetSetup { code: String, setup_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: String,
    pub category: Category,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    /// Unix milliseconds.
    pub at: i64,
    #[serde(default)]
    pub read: bool,
    /// Who it's about (a friend code), for their face.
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub target: Option<Target>,
    #[serde(default)]
    pub actions: Vec<Action>,
    /// Unread notifications with the same group fold into one ("3 messages from Alex").
    #[serde(default)]
    pub group: Option<String>,
    /// How many folded into this one.
    #[serde(default = "one")]
    pub count: u32,
}

fn one() -> u32 {
    1
}

impl Notification {
    pub fn new(id: impl Into<String>, category: Category, title: impl Into<String>, at: i64) -> Self {
        Self { id: id.into(), category, title: clip(&title.into(), TITLE_LIMIT), body: None, at, read: false, actor: None, target: None, actions: Vec::new(), group: None, count: 1 }
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        let body = clip(&body.into(), BODY_LIMIT);
        self.body = (!body.is_empty()).then_some(body);
        self
    }

    pub fn actor(mut self, code: impl Into<String>) -> Self {
        self.actor = Some(code.into());
        self
    }

    pub fn target(mut self, target: Target) -> Self {
        self.target = Some(target);
        self
    }

    pub fn action(mut self, action: Action) -> Self {
        self.actions.push(action);
        self
    }

    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }
}

/// One line, no control characters, not too long.
fn clip(text: &str, limit: usize) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= limit {
        return text;
    }
    let mut clipped: String = text.chars().take(limit - 1).collect();
    clipped.push('…');
    clipped
}

/// Which notifications alert, and how. Every one is kept in the list whatever these say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationPrefs {
    /// Desktop notifications while Wisp's window isn't in front.
    pub desktop: bool,
    pub friend_requests: bool,
    pub messages: bool,
    pub invites: bool,
    /// Friends coming online or starting to host.
    pub friend_activity: bool,
    pub servers: bool,
    /// Nothing pops up while a game is running (it's all in the list afterwards).
    pub quiet_while_playing: bool,
    /// A soft sound with alerts inside Wisp.
    pub sound: bool,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self { desktop: true, friend_requests: true, messages: true, invites: true, friend_activity: false, servers: true, quiet_while_playing: true, sound: false }
    }
}

impl NotificationPrefs {
    pub fn allows(&self, category: Category) -> bool {
        match category {
            Category::FriendRequests => self.friend_requests,
            Category::Messages => self.messages,
            Category::Invites => self.invites,
            Category::FriendActivity => self.friend_activity,
            Category::Servers => self.servers,
            // You asked for these; they always come.
            Category::Joining | Category::System => true,
        }
    }
}

/// What's going on when a notification arrives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Moment {
    /// Wisp's window is in front.
    pub focused: bool,
    /// A game is running.
    pub playing: bool,
    /// The player set themselves busy (do not disturb).
    pub busy: bool,
    /// The conversation open on screen right now.
    pub viewing: Option<String>,
    /// The friend it's from is muted.
    pub muted: bool,
}

/// How a notification shows itself beyond the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Alert {
    /// Just the list (and the bell's count).
    Quiet,
    /// A toast inside Wisp.
    InApp,
    /// The system's own notification (Wisp isn't in front).
    Desktop,
}

/// Whether a notification pops up, and where.
pub fn alert_for(notification: &Notification, prefs: &NotificationPrefs, moment: &Moment) -> Alert {
    let looking_at_it = moment.focused
        && match &notification.target {
            Some(Target::Conversation { conversation }) => moment.viewing.as_deref() == Some(conversation.as_str()),
            _ => false,
        };
    if looking_at_it || moment.muted || !prefs.allows(notification.category) {
        return Alert::Quiet;
    }
    // Joining is something you're waiting on: it always says how it went.
    let asked_for = notification.category == Category::Joining;
    if !asked_for && (moment.busy || (moment.playing && prefs.quiet_while_playing)) {
        return Alert::Quiet;
    }
    if moment.focused || !prefs.desktop {
        Alert::InApp
    } else {
        Alert::Desktop
    }
}

/// The notifications kept, newest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationLog {
    pub items: Vec<Notification>,
}

impl NotificationLog {
    /// Adds one, folding it into an unread one of the same group. Returns the one now shown.
    pub fn push(&mut self, notification: Notification) -> Notification {
        if let Some(group) = &notification.group
            && let Some(index) = self.items.iter().position(|item| !item.read && item.group.as_ref() == Some(group))
        {
            let mut folded = self.items.remove(index);
            folded.count += 1;
            folded.at = notification.at;
            folded.title = notification.title;
            folded.body = notification.body;
            folded.actions = notification.actions;
            self.items.insert(0, folded.clone());
            return folded;
        }
        self.items.retain(|item| item.id != notification.id);
        self.items.insert(0, notification.clone());
        self.items.truncate(KEPT);
        notification
    }

    pub fn unread(&self) -> usize {
        self.items.iter().filter(|item| !item.read).count()
    }

    pub fn mark_read(&mut self, id: &str) -> bool {
        self.items.iter_mut().find(|item| item.id == id && !item.read).map(|item| item.read = true).is_some()
    }

    pub fn mark_all_read(&mut self) -> usize {
        let mut changed = 0;
        for item in self.items.iter_mut().filter(|item| !item.read) {
            item.read = true;
            changed += 1;
        }
        changed
    }

    /// Marks read what a phone showed: everything up to a moment but messages, which are read in
    /// their chats.
    pub fn mark_seen(&mut self, until: i64) -> usize {
        let mut changed = 0;
        for item in self.items.iter_mut().filter(|item| !item.read && item.at <= until && item.category != Category::Messages) {
            item.read = true;
            changed += 1;
        }
        changed
    }

    /// Marks read whatever leads to `target` (opening a conversation reads its messages).
    pub fn mark_read_for(&mut self, target: &Target) -> usize {
        let mut changed = 0;
        for item in self.items.iter_mut().filter(|item| !item.read && item.target.as_ref() == Some(target)) {
            item.read = true;
            changed += 1;
        }
        changed
    }

    /// Takes away the ones whose actions are done with (a request accepted elsewhere).
    pub fn settle(&mut self, done: impl Fn(&Action) -> bool) -> usize {
        let before = self.items.len();
        self.items.retain(|item| item.actions.is_empty() || !item.actions.iter().all(&done));
        before - self.items.len()
    }

    pub fn dismiss(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        before != self.items.len()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// The list on disk.
pub struct NotificationStore {
    path: PathBuf,
}

impl NotificationStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { path: dir.into().join("notifications.json") }
    }

    pub fn load(&self) -> NotificationLog {
        std::fs::read(&self.path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Saves atomically, readable only by this user (it can quote messages).
    pub fn save(&self, log: &NotificationLog) -> std::io::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: &str, at: i64) -> Notification {
        Notification::new(id, Category::Messages, "Alex: hi", at).actor("npub1alex").target(Target::Conversation { conversation: "friend:npub1alex".into() }).group("chat:friend:npub1alex")
    }

    #[test]
    fn messages_from_one_friend_fold_until_read() {
        let mut log = NotificationLog::default();
        log.push(message("a", 1));
        let folded = log.push(Notification { title: "Alex: you there?".into(), ..message("b", 2) });
        assert_eq!((folded.id.as_str(), folded.count, folded.title.as_str(), folded.at), ("a", 2, "Alex: you there?", 2));
        assert_eq!((log.items.len(), log.unread()), (1, 1));
        // Opening the conversation reads it; the next message starts a new one.
        assert_eq!(log.mark_read_for(&Target::Conversation { conversation: "friend:npub1alex".into() }), 1);
        log.push(message("c", 3));
        assert_eq!(log.items.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["c", "a"]);
        assert_eq!(log.unread(), 1);
    }

    #[test]
    fn what_a_phone_showed_is_read_but_messages_and_newer_ones_arent() {
        let mut log = NotificationLog::default();
        log.push(Notification::new("old", Category::Servers, "Server up", 1));
        log.push(message("chat", 2));
        log.push(Notification::new("shown", Category::System, "Linked", 3));
        log.push(Notification::new("later", Category::Servers, "Server down", 4));
        assert_eq!((log.mark_seen(3), log.mark_seen(3)), (2, 0));
        assert_eq!(log.items.iter().filter(|item| !item.read).map(|item| item.id.as_str()).collect::<Vec<_>>(), ["later", "chat"]);
    }

    #[test]
    fn the_list_keeps_the_newest_and_tidies_text() {
        let mut log = NotificationLog::default();
        for n in 0..250 {
            log.push(Notification::new(n.to_string(), Category::Servers, "Server up", n));
        }
        assert_eq!(log.items.len(), KEPT);
        assert_eq!(log.items[0].id, "249");
        assert_eq!(log.mark_all_read(), KEPT);
        assert!(log.dismiss("249") && !log.dismiss("249"));
        log.clear();
        assert!(log.items.is_empty());
        let tidy = Notification::new("x", Category::System, "two\nlines\u{7}  here", 0).body("x".repeat(500));
        assert_eq!(tidy.title, "two lines here");
        assert_eq!(tidy.body.as_ref().map(|body| body.chars().count()), Some(BODY_LIMIT));
        assert!(tidy.body.unwrap().ends_with('…'));
        assert_eq!(Notification::new("y", Category::System, "t", 0).body("   ").body, None);
    }

    #[test]
    fn requests_settle_once_answered() {
        let mut log = NotificationLog::default();
        let request = Notification::new("r", Category::FriendRequests, "Sam wants to be friends", 1)
            .action(Action::AcceptFriend { code: "npub1sam".into() })
            .action(Action::DeclineFriend { code: "npub1sam".into() });
        log.push(request);
        log.push(Notification::new("s", Category::Servers, "Server up", 2));
        let answered = |action: &Action| matches!(action, Action::AcceptFriend { code } | Action::DeclineFriend { code } if code == "npub1sam");
        assert_eq!(log.settle(answered), 1);
        assert_eq!(log.items.len(), 1, "notifications without actions stay");
    }

    #[test]
    fn alerts_follow_focus_play_busy_and_settings() {
        let prefs = NotificationPrefs::default();
        let note = message("a", 1);
        let focused = Moment { focused: true, ..Default::default() };
        assert_eq!(alert_for(&note, &prefs, &focused), Alert::InApp);
        assert_eq!(alert_for(&note, &prefs, &Moment::default()), Alert::Desktop);
        // Already looking at that conversation: nothing pops up.
        let viewing = Moment { viewing: Some("friend:npub1alex".into()), ..focused.clone() };
        assert_eq!(alert_for(&note, &prefs, &viewing), Alert::Quiet);
        // ...but only while the window's in front.
        assert_eq!(alert_for(&note, &prefs, &Moment { focused: false, ..viewing }), Alert::Desktop);
        assert_eq!(alert_for(&note, &prefs, &Moment { playing: true, ..Default::default() }), Alert::Quiet);
        assert_eq!(alert_for(&note, &NotificationPrefs { quiet_while_playing: false, ..prefs.clone() }, &Moment { playing: true, ..Default::default() }), Alert::Desktop);
        assert_eq!(alert_for(&note, &prefs, &Moment { busy: true, focused: true, ..Default::default() }), Alert::Quiet);
        assert_eq!(alert_for(&note, &prefs, &Moment { muted: true, focused: true, ..Default::default() }), Alert::Quiet);
        assert_eq!(alert_for(&note, &NotificationPrefs { messages: false, ..prefs.clone() }, &focused), Alert::Quiet);
        assert_eq!(alert_for(&note, &NotificationPrefs { desktop: false, ..prefs.clone() }, &Moment::default()), Alert::InApp);
        // Joining always says how it went, busy or playing.
        let joining = Notification::new("j", Category::Joining, "Couldn't join", 1);
        assert_eq!(alert_for(&joining, &prefs, &Moment { busy: true, playing: true, ..Default::default() }), Alert::Desktop);
        // Friends coming online is off until asked for.
        assert_eq!(alert_for(&Notification::new("o", Category::FriendActivity, "Alex is on", 1), &prefs, &focused), Alert::Quiet);
    }

    #[test]
    fn saved_and_read_back() {
        let dir = std::env::temp_dir().join(format!("wisp-notifications-{}", std::process::id()));
        let store = NotificationStore::new(&dir);
        assert_eq!(store.load(), NotificationLog::default());
        let mut log = NotificationLog::default();
        log.push(message("a", 1).action(Action::OpenChat { conversation: "friend:npub1alex".into() }));
        store.save(&log).unwrap();
        assert_eq!(store.load(), log);
        // An older file without counts still reads.
        std::fs::write(dir.join("notifications.json"), r#"{"items":[{"id":"x","category":"servers","title":"Up","at":1}]}"#).unwrap();
        assert_eq!(store.load().items[0].count, 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
