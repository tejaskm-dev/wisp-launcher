//! Chat of friends' servers for the phone's own account: it asks their Wisp for it itself, the way
//! a computer's Wisp does (`src-tauri/src/server_chat.rs`; what both need is in `follow`).

use super::*;
use wisp_core::server_chat::follow::{self, Answer, Following, SAID_WITHIN, Server, last_from_host, shown};
use wisp_core::server_chat::store::ServerChats;
use wisp_core::server_chat::{ChatLine, Place, say};

#[derive(Default)]
pub struct Servers {
    pub(super) chats: SyncMutex<ServerChats>,
    pub(super) following: SyncMutex<HashMap<String, Following>>,
}

fn key(code: &str, server_id: &str) -> String {
    Place::Friend { code: code.to_string(), server_id: server_id.to_string() }.key()
}

fn hosts(conversation: &str, code: &str) -> bool {
    matches!(Place::parse(conversation), Some(Place::Friend { code: host, .. }) if host == code)
}

impl Friends {
    fn servers(&self) -> Option<&Servers> {
        self.0.own.as_ref().map(|own| &own.servers)
    }

    fn is_here(&self, code: &str) -> bool {
        lock(&self.0.seen).get(code).is_some_and(|seen| now_ms() - seen.at < social::PRESENCE_TTL_MS && seen.status != Status::Offline)
    }

    /// The servers friends have up now.
    fn up_now(&self) -> Vec<(String, ServerCard)> {
        let now = now_ms();
        let seen = lock(&self.0.seen);
        let on = seen.iter().filter(|(_, seen)| now - seen.at < social::PRESENCE_TTL_MS && seen.status != Status::Offline);
        on.flat_map(|(code, seen)| seen.hosting.iter().map(|card| (code.clone(), card.clone()))).collect()
    }

    fn card_of(&self, code: &str, server_id: &str) -> Option<ServerCard> {
        if !self.is_here(code) {
            return None;
        }
        lock(&self.0.seen).get(code)?.hosting.iter().find(|card| card.id == server_id).cloned()
    }

    /// The servers whose chat is listed: the ones heard from before, and the ones up now that a phone
    /// can join, over the internet or (its host says so by giving out a number) at home.
    fn listed(&self) -> Vec<(String, String, String)> {
        let Some(servers) = self.servers() else {
            return Vec::new();
        };
        let up = self.up_now();
        let known: Vec<String> = lock(&servers.chats).entries().keys().cloned().collect();
        let offered: Vec<String> = lock(&servers.following).iter().filter(|(_, follow)| follow.proof.is_some()).map(|(conversation, _)| conversation.clone()).collect();
        self.followed().into_iter().filter(|(code, server_id, _)| {
            let conversation = key(code, server_id);
            known.contains(&conversation)
                || up.iter().any(|(host, card)| host == code && card.id == *server_id && card.phones.is_some())
                || offered.contains(&conversation)
        }).collect()
    }

    /// The servers whose chat is asked for: the ones heard from before, and all that are up now. Not
    /// what was taken off the list.
    fn followed(&self) -> Vec<(String, String, String)> {
        let Some(servers) = self.servers() else {
            return Vec::new();
        };
        let kept: Vec<(String, bool, String)> = lock(&servers.chats).entries().iter().map(|(key, entry)| (key.clone(), entry.hidden, entry.name.clone())).collect();
        let mut found: Vec<(String, String, String)> = kept
            .iter()
            .filter(|(_, hidden, _)| !hidden)
            .filter_map(|(key, _, name)| match Place::parse(key) {
                Some(Place::Friend { code, server_id }) => Some((code, server_id, name.clone())),
                _ => None,
            })
            .collect();
        for (code, card) in self.up_now() {
            if !kept.iter().any(|(known, ..)| *known == key(&code, &card.id)) {
                found.push((code, card.id, card.name));
            }
        }
        let data = lock(&self.0.data);
        found.retain(|(code, ..)| data.is_friend(code));
        found.sort();
        found
    }

    fn server_name(&self, code: &str, server_id: &str) -> String {
        let kept = || lock(&self.servers()?.chats).entry(&key(code, server_id)).map(|entry| entry.name.clone());
        self.card_of(code, server_id).map(|card| card.name).or_else(kept).filter(|name| !name.is_empty()).unwrap_or_else(|| format!("{}'s server", lock(&self.0.data).name_of(code)))
    }

    /// Asks the hosts of the servers that are up to pass their chat on, and again before an ask
    /// runs out.
    pub(super) async fn look_over(&self) {
        let (Some(servers), Some(net)) = (self.servers(), self.net_now().await) else {
            return;
        };
        if net.connected().await == 0 {
            return;
        }
        let quietly = lock(&self.0.data).availability == Availability::Invisible;
        let mut newly_silent = false;
        for (code, server_id, _) in self.followed() {
            let conversation = key(&code, &server_id);
            let open = lock(&self.0.viewing).as_deref() == Some(conversation.as_str());
            let up = self.card_of(&code, &server_id).is_some_and(|card| card.online);
            let (ask, silent) = lock(&servers.following).entry(conversation.clone()).or_default().look(up, open, quietly, now_ms());
            newly_silent |= silent;
            if ask {
                let after = last_from_host(lock(&servers.chats).lines(&conversation));
                let friends = self.clone();
                tokio::spawn(async move { friends.send(&code, &Message::ServerChatWatch { server_id, after, open }).await });
            }
        }
        if newly_silent {
            self.changed();
        }
    }

    /// A host passed on what's said on their server, or why it won't.
    pub(super) fn there_was_said(&self, from: &str, server_id: &str, lines: Vec<ChatLine>, answer: Answer) {
        let Some(servers) = self.servers() else {
            return;
        };
        let conversation = key(from, server_id);
        let (now, player) = (now_ms(), answer.player.clone());
        // Only what we asked for: a friend can't put servers on our list.
        let Some(changed) = lock(&servers.following).get_mut(&conversation).and_then(|follow| follow.answered(answer, now)) else {
            return;
        };
        let lines = follow::kept(lines, player.as_deref(), now);
        // Heard from: it stays on the list from here on, also while it's down.
        let known = player.is_some();
        if known || !lines.is_empty() {
            let name = self.server_name(from, server_id);
            let viewing = lock(&self.0.viewing).as_deref() == Some(conversation.as_str());
            let mut chats = lock(&servers.chats);
            // The first we hear of it is what was said before we came: nothing to catch up on.
            let from_the_start = last_from_host(chats.lines(&conversation)).is_none();
            let any = !lines.is_empty();
            chats.add(&conversation, lines);
            chats.edit(&conversation, |entry| {
                entry.name = name;
                entry.seen = entry.seen.max(now - now % 60_000);
                entry.hidden &= !any;
            });
            if viewing || from_the_start {
                chats.mark_read(&conversation);
            }
            drop(chats);
            if any {
                self.chat_changed(&conversation);
                self.changed();
                return;
            }
        }
        if changed {
            self.changed();
        }
    }

    /// The host's word on something we said there.
    pub(super) fn they_answered(&self, from: &str, server_id: &str, id: &str, line: Option<ChatLine>, error: Option<String>) {
        let conversation = key(from, server_id);
        if self.servers().is_some_and(|servers| follow::settle(&mut lock(&servers.chats), &conversation, id, line, error)) {
            self.chat_changed(&conversation);
        }
    }

    /// Not friends any more, so none of their servers are followed. `forget`: nor kept.
    pub(super) fn forget_servers_of(&self, code: &str, forget: bool) {
        let Some(servers) = self.servers() else {
            return;
        };
        if forget {
            let mut chats = lock(&servers.chats);
            let theirs: Vec<String> = chats.entries().keys().filter(|conversation| hosts(conversation, code)).cloned().collect();
            for conversation in theirs {
                chats.forget(&conversation);
            }
        }
        lock(&servers.following).retain(|conversation, _| !hosts(conversation, code));
    }

    pub(super) fn unread_there(&self) -> usize {
        let Some(servers) = self.servers() else {
            return 0;
        };
        let listed = self.listed();
        let mut chats = lock(&servers.chats);
        let keys = listed.iter().map(|(code, server_id, _)| key(code, server_id));
        keys.filter(|key| !chats.entry(key).is_some_and(|entry| entry.muted)).collect::<Vec<_>>().iter().map(|key| chats.unread(key)).sum()
    }

    /// Every server chat, the way a computer's Wisp shows them.
    pub(super) fn server_chats(&self) -> Vec<Value> {
        self.listed().iter().map(|(code, server_id, _)| self.server_chat(code, server_id)).collect()
    }

    fn server_chat(&self, code: &str, server_id: &str) -> Value {
        let Some(servers) = self.servers() else {
            return Value::Null;
        };
        let (conversation, now) = (key(code, server_id), now_ms());
        let (host, name) = (lock(&self.0.data).name_of(code), self.server_name(code, server_id));
        let card = self.card_of(code, server_id);
        let state = match &card {
            Some(card) if card.online => "running",
            Some(card) if card.starting => "starting",
            _ => "stopped",
        };
        let follow = lock(&servers.following).get(&conversation).cloned().unwrap_or_default();
        let proof = follow.proof.as_ref().filter(|_| follow.refused.is_some());
        let why = match proof {
            // There's no other way to show it from a phone.
            Some(number) if state == "running" => Some(format!("Say {number} in the game's chat once, and {host}'s Wisp knows it's you.")),
            _ => follow.why(&Server { name: &name, host: &host, host_on: self.is_here(code), state }, now),
        };
        let mut chats = lock(&servers.chats);
        json!({
            "conversation": conversation,
            "kind": "friend",
            "name": name,
            "serverId": server_id,
            "host": code,
            "hostName": host,
            "state": state,
            "players": [],
            "online": card.as_ref().map(|card| card.players),
            "maxPlayers": card.as_ref().map(|card| card.max_players),
            "player": follow.player,
            "canSend": why.is_none(),
            "why": why,
            "proof": proof,
            "notice": (follow.silent(now) && state == "running").then(|| format!("{host}'s Wisp isn't passing this chat on right now.")),
            "muted": chats.entry(&conversation).is_some_and(|entry| entry.muted),
            "unread": chats.unread(&conversation),
            "last": chats.lines(&conversation).last().map(shown),
        })
    }

    pub(super) fn messages_there(&self, conversation: &str) -> Value {
        self.servers().map(|servers| json!(lock(&servers.chats).lines(conversation).iter().map(shown).collect::<Vec<_>>())).unwrap_or(json!([]))
    }

    /// A server's chat was opened: what's said there, read from now on.
    pub(super) fn read_there(&self, conversation: &str) -> Value {
        if self.servers().is_some_and(|servers| lock(&servers.chats).entry(conversation).is_some() && lock(&servers.chats).mark_read(conversation)) {
            self.changed();
        }
        self.messages_there(conversation)
    }

    pub(super) fn say_there(&self, conversation: &str, text: &str) -> Result<Value, String> {
        let (Some(servers), Some(Place::Friend { code, server_id })) = (self.servers(), Place::parse(conversation)) else {
            return Err("There's no such conversation.".into());
        };
        let text = say::clean(text);
        if text.is_empty() {
            return Err("Write something first.".into());
        }
        if let Some(why) = self.server_chat(&code, &server_id)["why"].as_str() {
            return Err(why.to_string());
        }
        let known = lock(&servers.following).get(conversation).and_then(|follow| follow.player.clone());
        let player = known.unwrap_or_else(|| lock(&self.0.data).profile.name.clone());
        let id = follow::sending(&mut lock(&servers.chats), conversation, player, &text, now_ms());
        self.hand_over(code, server_id, id, text);
        self.changed();
        Ok(self.messages_there(conversation))
    }

    /// Hands the host's Wisp something of ours to say, and waits for its word.
    fn hand_over(&self, code: String, server_id: String, id: String, text: String) {
        let friends = self.clone();
        tokio::spawn(async move {
            let conversation = key(&code, &server_id);
            let problem = if friends.send(&code, &Message::ServerChatSay { server_id, id: id.clone(), text }).await {
                tokio::time::sleep(SAID_WITHIN).await;
                format!("{}'s Wisp didn't answer, so it may not have been said.", lock(&friends.0.data).name_of(&code))
            } else {
                "It didn't go through. Check your internet.".into()
            };
            if friends.servers().is_some_and(|servers| follow::failed(&mut lock(&servers.chats), &conversation, &id, &problem)) {
                friends.chat_changed(&conversation);
            }
        });
    }

    /// What can be done with a server's chat, and with what we said in it.
    pub(super) fn do_there(&self, method: &str, conversation: &str, params: &Value) -> Result<(), String> {
        let (Some(servers), Some(Place::Friend { code, server_id })) = (self.servers(), Place::parse(conversation)) else {
            return Err("There's no such conversation.".into());
        };
        let id = params["id"].as_str().unwrap_or_default();
        match method {
            "set_server_chat_muted" => {
                let name = self.server_name(&code, &server_id);
                lock(&servers.chats).edit(conversation, |entry| {
                    entry.muted = params["muted"].as_bool().unwrap_or(false);
                    entry.name = name;
                });
            }
            "forget_server_chat" => {
                let mut chats = lock(&servers.chats);
                chats.forget(conversation);
                // Remembered as taken away, or it would be back as soon as the server is up.
                chats.edit(conversation, |entry| entry.hidden = true);
                drop(chats);
                lock(&servers.following).remove(conversation);
            }
            "retry_chat" => {
                let text = follow::again(&mut lock(&servers.chats), conversation, id).ok_or("That message is gone.")?;
                self.hand_over(code, server_id, id.to_string(), text);
            }
            _ => {
                let mut chats = lock(&servers.chats);
                if !(chats.lines(conversation).iter().any(|kept| kept.mine && kept.line.id == id) && chats.delete(conversation, id)) {
                    return Err("Only your own messages can be deleted.".into());
                }
            }
        }
        self.chat_changed(conversation);
        Ok(())
    }
}
